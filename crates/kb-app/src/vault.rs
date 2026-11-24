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

pub fn open(folder: &std::path::Path) -> Arc<Vault> {
    let vault = Arc::new(Vault::open(folder).unwrap_or_else(|e| panic!("打不开知识库 {}：{e}", folder.display())));
    if vault.snapshot().nodes.is_empty() {
        crate::demo::seed(&Engine::new(vault.clone()));
    }
    vault
}

/// 接上混合检索（design/retrieval.md）：后台线程加载或第一次下载模型，不挡启动；没好之前 search 只用全文。
/// 设置读不了就用默认值。离屏截图和测速不接，免得为一次性的进程去下载模型。
pub fn attach_retrieval(vault: &Arc<Vault>, folder: &std::path::Path) {
    let settings = kb_retrieval::Settings::load(folder).unwrap_or_else(|e| {
        eprintln!("检索设置有错，用默认值：{e}");
        kb_retrieval::Settings::defaults()
    });
    vault.set_retriever(kb_retrieval::start(vault.clone(), settings));
}
