//! "哪些文件属于一个库"的唯一定义：备份和挪库都问这里。
//! 可丢的（主人锁、日志、缓存，都能重新生成）不算；其余全算，包括 `.kb/` 里的数据库、它的 WAL 和损坏时挪走的 `kb.sqlite.broken-*`
//! （后者是恢复现场，挪库要原样带走）。备份再在这之上自己去掉数据库本体（换成一致的副本），见 backup.rs。

use std::{fs, path::Path};

/// 整个跳过的（相对库根，用 `/`）。
fn disposable(rel: &str) -> bool {
    matches!(rel, ".kb/owner.lock" | ".kb/logs" | ".kb/cache")
}

/// 库里的文件：（相对路径用 `/`，大小），按路径排序；文件夹不单列。
pub fn files(root: &Path) -> Result<Vec<(String, u64)>, String> {
    fn walk(root: &Path, dir: &Path, out: &mut Vec<(String, u64)>) -> Result<(), String> {
        for e in fs::read_dir(dir).map_err(|e| format!("读不了 {}：{e}", dir.display()))? {
            let e = e.map_err(|e| e.to_string())?;
            let (path, meta) = (e.path(), e.metadata().map_err(|e| e.to_string())?);
            let rel = path.strip_prefix(root).map_err(|e| e.to_string())?.to_string_lossy().replace(std::path::MAIN_SEPARATOR, "/");
            if disposable(&rel) {
                continue;
            }
            if meta.is_dir() {
                walk(root, &path, out)?;
            } else {
                out.push((rel, meta.len()));
            }
        }
        Ok(())
    }
    let mut out = Vec::new();
    walk(root, root, &mut out)?;
    out.sort();
    Ok(out)
}
