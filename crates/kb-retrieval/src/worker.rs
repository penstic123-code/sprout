//! 后台线程：收"快照变了"的通知，合并成一次，只给变了的块算向量。
//! 写入线程和界面都不等它：通知只是往通道里放一个空信号。去重靠块的内容哈希（sync.rs），
//! 所以重复的通知、没改内容的保存都不会重算。

use std::{
    collections::HashMap,
    sync::{mpsc, Arc, OnceLock, RwLock},
    thread,
};

use kb_domain::{BlockVec, Id, VectorStore};

use crate::{flat::Flat, hybrid::Retrieval, registry, settings::Settings, sync};

/// 启动检索：开后台线程（加载或下载模型、读入已有向量、之后跟着快照更新）。
/// 返回的 `Retrieval` 交给 `Vault::set_retriever`。
pub fn start(store: Arc<dyn VectorStore>, settings: Settings) -> Arc<Retrieval> {
    let r = Arc::new(Retrieval { store: store.clone(), settings, embedder: OnceLock::new(), index: RwLock::new(Box::new(Flat::default())) });
    let (tx, rx) = mpsc::channel::<()>();
    store.on_change(Box::new(move || {
        let _ = tx.send(());
    }));
    let worker = r.clone();
    thread::spawn(move || {
        if let Err(e) = run(&worker, rx) {
            eprintln!("向量检索停了，改为只用全文：{e}");
        }
    });
    r
}

fn run(r: &Retrieval, rx: mpsc::Receiver<()>) -> Result<(), String> {
    let embedder = registry::build(&r.settings)?;
    let model = embedder.model().to_string();
    let mut have: HashMap<(Id, u32), String> = HashMap::new();
    {
        let mut idx = r.index.write().expect("索引锁坏了");
        for v in r.store.all_vectors(&model).map_err(|e| e.to_string())? {
            have.insert((v.id, v.block), v.hash);
            idx.put(v.id, v.block, v.vec);
        }
    }
    let _ = r.embedder.set(embedder.clone());
    // 启动时先对一遍；之后每批通知合并成一次。
    loop {
        let todo = sync::plan(&r.store.snapshot().nodes, &have);
        let mut sink = |put: Vec<BlockVec>, remove: Vec<(Id, u32)>| -> Result<(), String> {
            let mut idx = r.index.write().expect("索引锁坏了");
            remove.iter().for_each(|&(id, b)| idx.remove(id, b));
            put.iter().for_each(|v| idx.put(v.id, v.block, v.vec.clone()));
            drop(idx);
            r.store.put_vectors(&model, put, remove).map_err(|e| e.to_string())
        };
        sync::run(todo, &mut have, &*embedder, r.settings.batch, &mut sink)?;
        if rx.recv().is_err() {
            return Ok(());
        }
        rx.try_iter().for_each(drop);
    }
}
