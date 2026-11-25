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

/// 白板要的设置 `[space]`（框的几何、合并线数）：和命令层同一份设置。开着知识库时传 `engine.settings()`；
/// 离屏截图、聊天里的预览、测速没有知识库，传 `kb_command::Settings::load(None)` 的默认值。
pub fn space(s: &kb_command::Settings) -> kb_scene::space::Config {
    kb_scene::space::Config { geometry: s.space.geometry(), lines: s.space.lines }
}

/// 没有知识库时的默认 `[space]`。
pub fn default_space() -> kb_scene::space::Config {
    space(&kb_command::Settings::load(None).expect("默认命令层设置"))
}
