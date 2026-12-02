//! `kb <知识库> backup <备份.zip>` 做一份备份；`kb restore <备份.zip> <新文件夹>` 恢复成新文件夹（不碰任何现有库）。
//! 和界面是同一个实现：kb-store 的 `backup`（design/data.md「备份和恢复」）。

use std::path::{Path, PathBuf};

use kb_store::{backup, Vault};

pub fn run(vault: &Path, store: &Vault, args: &[String]) -> Result<(), String> {
    let [out] = args else { return Err("用法：kb <知识库文件夹> backup <备份.zip>".into()) };
    let zip = backup::backup(store, vault, &PathBuf::from(out))?;
    println!("已备份 → {}", zip.display());
    Ok(())
}

pub fn restore(args: &[String]) -> Result<(), String> {
    let [zip, to] = args else { return Err("用法：kb restore <备份.zip> <新文件夹>".into()) };
    let dir = backup::restore(Path::new(zip), Path::new(to))?;
    println!("已恢复 → {}", dir.display());
    Ok(())
}
