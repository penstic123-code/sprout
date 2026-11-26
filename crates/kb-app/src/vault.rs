//! 打开知识库：命令行给的文件夹，或默认的演示知识库；空的就写进演示笔记。
//! 这里是存储和命令层接线的地方（plan.md 2.2：kb-command 不认识 kb-store）。

use std::{path::PathBuf, sync::Arc};

use kb_command::Engine;
use kb_domain::Store;
use kb_store::Vault;

pub fn default_folder() -> PathBuf {
    let base = std::env::var_os("APPDATA").map(PathBuf::from).unwrap_or_default();
    base.join("knowledge-engine").join("demo-vault")
}

pub fn open(folder: &std::path::Path) -> (Arc<Vault>, Arc<Engine>) {
    // 默认演示库是旧版本生成的就重新生成；用户自己指定的库不碰。
    if folder == default_folder() {
        crate::demo::reset_if_stale(folder);
    }
    let vault = Arc::new(Vault::open(folder).unwrap_or_else(|e| panic!("打不开知识库 {}：{e}", folder.display())));
    let settings = kb_command::Settings::load(Some(folder)).unwrap_or_else(|e| {
        eprintln!("命令层设置有错，用默认值：{e}");
        kb_command::Settings::load(None).expect("默认命令层设置")
    });
    let engine = Arc::new(Engine::new(vault.clone(), settings));
    if vault.snapshot().nodes.is_empty() {
        crate::demo::seed(&engine);
        crate::demo::images(folder);
        crate::demo::mark(folder);
    }
    if vault.recovery().is_some() {
        crate::restore::board(&vault, &engine);
    }
    (vault, engine)
}

/// 数据库坏了或丢了之后给用户的一句话（界面安静地显示一会儿）；没出事返回 None。
pub fn lost_notice(vault: &Vault) -> Option<String> {
    vault.recovery().map(|_| "白板位置和聊天记录已丢失".to_string())
}

/// 接上混合检索（design/retrieval.md）：后台线程加载或第一次下载模型，不挡启动；没好之前 search 只用全文。
/// 离屏截图和测速不接，免得为一次性的进程去下载模型。
pub fn attach_retrieval(vault: &Arc<Vault>, folder: &std::path::Path) {
    kb_retrieval::attach(vault.clone(), folder);
}

/// 接上附件取文字（design/inbox.md 5.5）：起文档线程（全程序唯一一条，阅读页以后也用这一条，所以把 `Reader` 交回去留着），
/// 取文字的客户端排在它最低一档。files/ 里已有的文件打开时都排一遍（库重建后缺的行这样补上，已取过的只算一次哈希就跳过），
/// 之后每放进一个文件排一个。结果经存储接口写 `extract` 表；拿弱引用，不让取文字拖住知识库关不掉。
pub fn attach_extract(vault: &Arc<Vault>, folder: &std::path::Path) -> kb_reader::Reader {
    let mut reader = kb_reader::Reader::start(pdfium_dir());
    let settings = kb_reader::extract::Settings::load(Some(folder)).unwrap_or_else(|e| {
        eprintln!("取文字设置有错，用默认值：{e}");
        kb_reader::extract::Settings::load(None).expect("默认取文字设置")
    });
    let (known, done) = (Arc::downgrade(vault), Arc::downgrade(vault));
    let extractor = kb_reader::extract::Extractor::start(
        &mut reader,
        settings,
        // 查不了当没取过：多取一遍无害，整份替换
        move |hash| known.upgrade().is_some_and(|v| v.has_extract(hash).unwrap_or(false)),
        move |hash, pages| {
            if let Some(v) = done.upgrade() {
                let _ = v.put_extract(hash, pages);
            }
        },
    );
    for entry in std::fs::read_dir(folder.join(kb_domain::media::FILES_DIR)).into_iter().flatten().flatten() {
        extractor.add(&entry.path());
    }
    vault.on_import(move |path| extractor.add(path));
    reader
}

/// pdfium.dll 在哪：发布版在程序旁边（scripts/package.ps1 放的）；开发时用 scripts/fetch-pdfium.ps1 下到仓库里的那份。
fn pdfium_dir() -> PathBuf {
    let exe = std::env::current_exe().ok().and_then(|p| p.parent().map(PathBuf::from)).unwrap_or_default();
    if exe.join("pdfium.dll").exists() { exe } else { PathBuf::from(concat!(env!("CARGO_MANIFEST_DIR"), "/../../third_party/pdfium/bin")) }
}

/// 白板要的设置 `[space]`（框的几何、合并线数）：和命令层同一份设置。开着知识库时传 `engine.settings()`；
/// 离屏截图、聊天里的预览、测速没有知识库，传 `kb_command::Settings::load(None)` 的默认值。
pub fn space(s: &kb_command::Settings) -> kb_scene::space::Config {
    kb_scene::space::Config { geometry: s.space.geometry(), lines: s.space.lines }
}

/// 没有知识库时的默认 `[space]`。
pub fn default_space() -> kb_scene::space::Config {
    space(&kb_command::Settings::load(None).expect("默认命令层设置"))
}
