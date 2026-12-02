//! 后台线程：收"快照变了"的通知，合并成一次，只给变了的块算向量。
//! 写入线程和界面都不等它：通知只是往通道里放一个空信号。去重靠块的内容哈希（sync.rs），
//! 所以重复的通知、没改内容的保存都不会重算。

use std::{
    collections::HashMap,
    path::Path,
    sync::{mpsc, Arc, OnceLock, RwLock},
    thread,
    time::{Duration, Instant},
};

use kb_domain::{extract::Attachment, BlockVec, Id, VectorStore};

use crate::{blocks, flat::Flat, hybrid::Retrieval, registry, settings::Settings, sync};

/// 接上检索（唯一的接线入口，kb-app、kb-cli、kb-mcp 都调它）：读知识库的检索设置（读不了就用默认值并说一声），
/// 开后台线程（加载或下载模型、读入已有向量、之后跟着快照更新），装进存储，之后命令层的 `search` 自动走混合检索。
pub fn attach(store: Arc<dyn VectorStore>, vault: &Path) {
    let settings = Settings::load(Some(vault)).unwrap_or_else(|e| {
        eprintln!("检索设置有错，用默认值：{e}");
        Settings::load(None).expect("默认检索设置")
    });
    let r = Arc::new(Retrieval { store: Arc::downgrade(&store), settings, embedder: OnceLock::new(), index: RwLock::new(Box::new(Flat::default())), files: RwLock::default() });
    let (tx, rx) = mpsc::channel::<()>();
    store.on_change(Box::new(move || {
        let _ = tx.send(());
    }));
    store.set_retriever(r.clone());
    thread::spawn(move || {
        if let Err(e) = run(&r, rx) {
            eprintln!("向量检索停了，改为只用全文：{e}");
        }
    });
}

/// 取得模型：失败（多半是下载）就按设置里的间隔等一等再试，等的时候检索照常只用全文。
/// 等待时收到的快照通知直接丢掉（模型好了之后会对一遍）；知识库关掉（通道断了）返回 None。
fn open_embedder(r: &Retrieval, rx: &mpsc::Receiver<()>) -> Option<Arc<dyn crate::Embedder>> {
    let waits = &r.settings.bge.retry_backoff_secs;
    for attempt in 0.. {
        match registry::build(&r.settings) {
            Ok(e) => return Some(e),
            Err(e) => eprintln!("向量模型没准备好，只用全文，稍后重试：{e}"),
        }
        let secs = waits.get(attempt).or(waits.last()).copied().unwrap_or(600);
        let until = Instant::now() + Duration::from_secs(secs);
        while let Some(left) = until.checked_duration_since(Instant::now()) {
            if let Err(mpsc::RecvTimeoutError::Disconnected) = rx.recv_timeout(left) {
                return None;
            }
        }
    }
    None
}

/// 知识库关掉（存储释放）后线程自己结束。
fn run(r: &Retrieval, rx: mpsc::Receiver<()>) -> Result<(), String> {
    let gone = || "知识库已关闭".to_string();
    let Some(embedder) = open_embedder(r, &rx) else { return Ok(()) };
    let model = embedder.model().to_string();
    let mut have: HashMap<(Id, u32), String> = HashMap::new();
    {
        let mut idx = r.index.write().expect("索引锁坏了");
        let store = r.store.upgrade().ok_or_else(gone)?;
        for v in store.all_vectors(&model).map_err(|e| e.to_string())? {
            have.insert((v.id, v.block), v.hash);
            idx.put(v.id, v.block, v.vec);
        }
    }
    let _ = r.embedder.set(embedder.clone());
    // 附件文字：先取走脏表再读全库（顺序反了会漏掉读的间隙里的变动），之后每次只重读脏表里的卡
    r.store.upgrade().ok_or_else(gone)?.take_attachment_dirty();
    refresh_files(r, None)?;
    // 启动时先对一遍；之后每批通知合并成一次。
    loop {
        // 存储只在读快照和每批写库时借一下：算向量很慢，期间不能攥着强引用，不然这时关库会跳过 Vault 的收尾（clean 标记）。
        let Some(store) = r.store.upgrade() else { return Ok(()) };
        let todo = sync::plan(&store.snapshot().nodes, &r.files.read().expect("附件文字锁坏了"), &have);
        drop(store);
        let mut sink = |put: Vec<BlockVec>, remove: Vec<(Id, u32)>| -> Result<(), String> {
            let store = r.store.upgrade().ok_or_else(gone)?;
            let mut idx = r.index.write().expect("索引锁坏了");
            remove.iter().for_each(|&(id, b)| idx.remove(id, b));
            put.iter().for_each(|v| idx.put(v.id, v.block, v.vec.clone()));
            drop(idx);
            store.put_vectors(&model, put, remove).map_err(|e| e.to_string())
        };
        sync::run(todo, &mut have, &*embedder, r.settings.batch, &mut sink)?;
        if rx.recv().is_err() {
            return Ok(());
        }
        rx.try_iter().for_each(drop);
        let Some(store) = r.store.upgrade() else { return Ok(()) };
        for id in store.take_attachment_dirty() {
            refresh_files(r, Some(id))?;
        }
    }
}

/// 从存储重读附件文字并切块（`node` 为 None = 全库）：读到的整个替换，那张卡不再有附件就清掉。只有这里切附件的块。
fn refresh_files(r: &Retrieval, node: Option<Id>) -> Result<(), String> {
    let store = r.store.upgrade().ok_or("知识库已关闭")?;
    let found = store.attachments(node).map_err(|e| e.to_string())?;
    let mut by_node: HashMap<Id, Vec<Attachment>> = HashMap::new();
    for a in found {
        by_node.entry(a.node).or_default().push(a);
    }
    let mut files = r.files.write().expect("附件文字锁坏了");
    match node {
        Some(id) => drop(files.remove(&id)),
        None => files.clear(),
    }
    for (id, list) in by_node {
        files.insert(id, blocks::attached(&list, r.settings.chunk_chars));
    }
    Ok(())
}
