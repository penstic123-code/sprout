//! 打开知识库（开哪个由 library.rs 定）：开发工具（截图、测速）可以让空库写进演示笔记。库里已有的东西从不清掉。
//! 这里是存储和命令层接线的地方（plan.md 2.2：kb-command 不认识 kb-store）。

use std::sync::Arc;

use kb_command::Engine;
use kb_domain::Store;
use kb_store::Vault;

#[cfg(feature = "shots")]
/// 只有开发工具（截图、测速）没给文件夹时用：旧的演示库。正式程序开哪个库由 library.rs 定。
pub fn dev_folder() -> std::path::PathBuf {
    let base = std::env::var_os("APPDATA").map(std::path::PathBuf::from).unwrap_or_default();
    base.join("knowledge-engine").join("demo-vault")
}

/// `demo`：空库第一次打开时写不写演示笔记（`--empty` 不写）。
/// 打不开（比如另一个程序窗口已经开着这个库）回一句人话，由调用方提示并退出，不 panic。
pub fn open(folder: &std::path::Path, demo: bool) -> Result<(Arc<Vault>, Arc<Engine>), String> {
    // 一个库一个主人：kb-mcp 开着这个库就请它让出来，一次性的 kb 命令就等它做完（kb-bridge claim）；另一个程序窗口开着就打不开。
    let vault = Arc::new(kb_bridge::claim(folder).map_err(|e| format!("打不开知识库 {}：{e}", folder.display()))?);
    let settings = kb_command::Settings::load(Some(folder)).unwrap_or_else(|e| {
        eprintln!("命令层设置有错，用默认值：{e}");
        kb_command::Settings::load(None).expect("默认命令层设置")
    });
    let engine = Arc::new(Engine::new(vault.clone(), settings));
    if demo && vault.snapshot().nodes.is_empty() {
        crate::demo::seed(&engine);
        crate::demo::images(folder);
    }
    if vault.recovery().is_some() {
        if let Err(e) = crate::restore::board(&vault, &engine) {
            eprintln!("{e}");
        }
    }
    Ok((vault, engine))
}

/// 数据库坏了或丢了、有笔记文件读不了或有修改被搁置之后给用户的一句话（界面安静地显示一会儿）；没出事返回 None。
/// 具体是哪个文件、什么原因已经写进日志（存储层 problems）。
pub fn lost_notice(vault: &Vault) -> Option<String> {
    if vault.recovery().is_some() {
        return Some("白板位置和聊天记录已丢失".to_string());
    }
    (!vault.problems().is_empty()).then(|| "有笔记文件读不了，或有修改没能保存".to_string())
}

/// 接上混合检索（design/retrieval.md）：后台线程加载或第一次下载模型，不挡启动；没好之前 search 只用全文。
/// 离屏截图和测速不接，免得为一次性的进程去下载模型。
pub fn attach_retrieval(vault: &Arc<Vault>, folder: &std::path::Path) {
    kb_retrieval::attach(vault.clone(), folder);
}

/// 接上附件取文字（design/inbox.md 5.5）：在 main 起的那条文档线程上取一个客户端，取文字的客户端排在它最低一档。
/// 打开时在后台线程扫一遍 files/，只把还没取过字、或大小和修改时间变了的文件一次排上（库重建后、文件被替换后都这样补上）；
/// 之后每放进一个文件排一个。结果经存储接口写 `extract` / `extract_file`；拿弱引用，不让取文字拖住知识库关不掉。
pub fn attach_extract(vault: &Arc<Vault>, folder: &std::path::Path, reader: &mut kb_reader::Reader) {
    let settings = kb_reader::extract::Settings::load(Some(folder)).unwrap_or_else(|e| {
        eprintln!("取文字设置有错，用默认值：{e}");
        kb_reader::extract::Settings::load(None).expect("默认取文字设置")
    });
    let (known, done, scan) = (Arc::downgrade(vault), Arc::downgrade(vault), Arc::downgrade(vault));
    let root = folder.to_path_buf();
    let extractor = kb_reader::extract::Extractor::start(
        reader,
        settings,
        // 查不了当没取过：多取一遍无害，整份替换
        move |hash| known.upgrade().is_some_and(|v| v.has_extract(hash).unwrap_or(false)),
        move |path, stamp, hash, pages| {
            if let Some(v) = done.upgrade() {
                let _ = v.put_extract(&name(&root, path), stamp, hash, pages);
            }
        },
    );
    let files = folder.join(kb_domain::media::FILES_DIR);
    let root = folder.to_path_buf();
    let queue = extractor.clone();
    std::thread::Builder::new()
        .name("kb-extract-scan".into())
        .spawn(move || {
            let Some(stamps) = scan.upgrade().map(|v| v.extract_stamps()) else { return };
            // 读不了表就当全没取过：多算一遍哈希无害，已有的内容不会重取字
            let stamps = stamps.unwrap_or_default();
            let pending = std::fs::read_dir(&files).into_iter().flatten().flatten().filter_map(|entry| {
                let path = entry.path();
                let stamp = kb_domain::extract::FileStamp::of(&entry.metadata().ok()?);
                (stamps.get(&name(&root, &path)) != Some(&stamp)).then_some(path)
            });
            queue.add_all(pending.collect::<Vec<_>>());
        })
        .expect("起补取扫描线程");
    vault.on_import(move |path| extractor.add(path));
}

/// 知识库里的文件 → 存储认的名字：相对知识库文件夹、`/` 分隔（和笔记里 `media::attached` 解析出的一样，如 `files/书.pdf`）。
fn name(root: &std::path::Path, path: &std::path::Path) -> String {
    let rel = path.strip_prefix(root).expect("files/ 在知识库文件夹里");
    rel.components().map(|c| c.as_os_str().to_string_lossy()).collect::<Vec<_>>().join("/")
}

/// 没有知识库时的命令层设置（编进程序的默认值）。
pub fn default_settings() -> kb_command::Settings {
    kb_command::Settings::load(None).expect("默认命令层设置")
}

/// 白板要的设置 `[space]`（框的几何、合并线数）：和命令层同一份设置。开着知识库时传 `engine.settings()`；
/// 离屏截图、聊天里的预览、测速没有知识库，传 `kb_command::Settings::load(None)` 的默认值。
pub fn space(s: &kb_command::Settings) -> kb_scene::space::Config {
    kb_scene::space::Config { geometry: s.space.geometry(), lines: s.space.lines }
}

/// 没有知识库时的默认 `[space]`。
pub fn default_space() -> kb_scene::space::Config {
    space(&default_settings())
}
