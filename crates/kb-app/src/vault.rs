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

pub fn open(folder: Option<PathBuf>) -> Arc<Vault> {
    let folder = folder.unwrap_or_else(default_folder);
    let vault = Arc::new(Vault::open(&folder).unwrap_or_else(|e| panic!("打不开知识库 {}：{e}", folder.display())));
    if vault.snapshot().nodes.is_empty() {
        crate::demo::seed(&Engine::new(vault.clone()));
    }
    vault
}
