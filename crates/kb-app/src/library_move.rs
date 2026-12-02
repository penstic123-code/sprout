//! 把整个知识库挪到别的文件夹里（design/library.md「移动知识库」）。库在关着的时候才动：
//! 设置页记下"要挪"并重启（library.rs），新进程在打开库之前调这里的 `move_library`。
//! 同一个盘就改名（瞬间、不会拷到一半）；跨盘先整份拷到 `<目标>.partial`，核对文件数和大小、数据库过一遍
//! `quick_check`，通了才改名成正式的，最后删原来的。任何一步出错：原库原样留着，半成品清掉，回一句原因。

use std::{
    fs,
    path::{Path, PathBuf},
    time::{Duration, Instant},
};

/// 不带走的（文件夹整个跳过）：主人锁、日志、缓存（都能重新生成）。其余全拷，包括 `.kb/` 里的数据库和它的 WAL。
fn skipped(rel: &str) -> bool {
    matches!(rel, ".kb/owner.lock" | ".kb/logs" | ".kb/cache")
}

/// 库里要带走的文件：（相对路径用 `/`，大小），文件夹不单列（拷贝时按文件建）。
fn files(root: &Path) -> Result<Vec<(String, u64)>, String> {
    fn walk(root: &Path, dir: &Path, out: &mut Vec<(String, u64)>) -> Result<(), String> {
        for e in fs::read_dir(dir).map_err(|e| format!("读不了 {}：{e}", dir.display()))? {
            let e = e.map_err(|e| e.to_string())?;
            let (path, meta) = (e.path(), e.metadata().map_err(|e| e.to_string())?);
            let rel = path.strip_prefix(root).map_err(|e| e.to_string())?.to_string_lossy().replace(std::path::MAIN_SEPARATOR, "/");
            if skipped(&rel) {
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

/// 目标：`<parent>/<库文件夹名>`，被占就 `… 2`、`… 3`。
/// 拒绝：目标在库里面（挪不进自己肚子里）、就是库现在所在的文件夹（没动）。
/// 规范化的路径（Windows 上带 `\\?\` 前缀）只用来比较；目标按用户给的路径建，它会存进记录、显示在提示里。
pub fn destination(src: &Path, parent: &Path) -> Result<PathBuf, String> {
    let (real_src, real_parent) = (fs::canonicalize(src).map_err(|e| format!("找不到知识库：{e}"))?, fs::canonicalize(parent).map_err(|e| format!("找不到目标文件夹：{e}"))?);
    if real_parent.starts_with(&real_src) {
        return Err("不能移到知识库自己里面".into());
    }
    if real_src.parent() == Some(real_parent.as_path()) {
        return Err("知识库已经在这个文件夹里".into());
    }
    let name = real_src.file_name().ok_or("知识库没有名字")?.to_string_lossy().into_owned();
    let parent = std::path::absolute(parent).map_err(|e| format!("目标文件夹不对：{e}"))?;
    let dest = std::iter::once(parent.join(&name)).chain((2..).map(|n| parent.join(format!("{name} {n}")))).find(|p| !p.exists()).expect("数字用不完");
    Ok(dest)
}

/// 拿库的主人锁（和打开库用同一把）：别的进程占着就按 `wait_secs` 等，等不到就不动。
fn lock(src: &Path, wait_secs: u32) -> Result<fs::File, String> {
    let deadline = Instant::now() + Duration::from_secs(wait_secs.into());
    loop {
        match kb_store::owner::take(src) {
            Err(kb_domain::StoreError::Busy) if Instant::now() < deadline => std::thread::sleep(Duration::from_millis(200)),
            Err(kb_domain::StoreError::Busy) => return Err("知识库正在使用".into()),
            Err(e) => return Err(format!("锁不了知识库：{e}")),
            Ok(file) => return Ok(file),
        }
    }
}

/// 挪库，回新位置。整个过程拿着库的主人锁，所以库必须没人开着；`wait_secs`：锁被占时最多等多久。
pub fn move_library(src: &Path, parent: &Path, wait_secs: u32) -> Result<PathBuf, String> {
    move_with(src, parent, false, wait_secs)
}

/// `copy_only` 让测试走跨盘那条路（同盘改名总是先成）。
fn move_with(src: &Path, parent: &Path, copy_only: bool, wait_secs: u32) -> Result<PathBuf, String> {
    let dest = destination(src, parent)?;
    let owner = lock(src, wait_secs)?;
    // 拷贝要整个过程拿着锁（删原库之前不能有人开它）。
    let _owner = if copy_only {
        owner
    } else {
        // 锁文件在库里面，拿着它文件夹改不了名（Windows）：确认没人用之后先放开；改名那一刻有人开库，系统会拒绝。
        drop(owner);
        // 只有"跨盘"才退回拷贝；别的错（被占着、没权限）拷过去再删原库会把正在用的库删一半，直接停。
        match fs::rename(src, &dest) {
            Ok(()) => return Ok(dest),
            Err(e) if e.kind() == std::io::ErrorKind::CrossesDevices => lock(src, 0)?,
            Err(e) => return Err(format!("改不了名：{e}")),
        }
    };
    let partial = PathBuf::from(format!("{}.partial", dest.display()));
    copy_verified(src, &dest, &partial).inspect_err(|_| _ = fs::remove_dir_all(&partial))?;
    // 新位置已经完整：原库删不干净（被占着的文件）不算失败，只留一份旧的在原处，下次启动已经开新的。
    fs::remove_dir_all(src).unwrap_or_else(|e| eprintln!("旧知识库 {} 没删干净：{e}", src.display()));
    Ok(dest)
}

fn copy_verified(src: &Path, dest: &Path, partial: &Path) -> Result<(), String> {
    _ = fs::remove_dir_all(partial);
    let list = files(src)?;
    fs::create_dir_all(partial).map_err(|e| format!("建不出 {}：{e}", partial.display()))?;
    for (rel, _) in &list {
        let to = partial.join(rel);
        fs::create_dir_all(to.parent().unwrap_or(partial)).and_then(|()| fs::copy(src.join(rel), &to).map(|_| ())).map_err(|e| format!("拷 {rel} 失败：{e}"))?;
    }
    if files(partial)? != list {
        return Err("拷过去的文件和原来对不上".into());
    }
    let db = partial.join(".kb/kb.sqlite");
    if db.exists() {
        kb_store::backup::quick_check(&db).map_err(|e| format!("拷过去的{e}"))?;
    }
    fs::rename(partial, dest).map_err(|e| format!("改不了名：{e}"))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("kb-move-{name}-{}", std::process::id()));
        _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        dir
    }

    /// 一个带数据库、笔记、锁和日志的小库。
    fn vault(root: &Path) -> PathBuf {
        let v = root.join("lib");
        fs::create_dir_all(v.join(".kb/logs")).unwrap();
        fs::create_dir_all(v.join("notes")).unwrap();
        rusqlite::Connection::open(v.join(".kb/kb.sqlite")).unwrap().execute_batch("create table t(a); insert into t values (1);").unwrap();
        fs::write(v.join("notes/a.md"), "hello").unwrap();
        fs::write(v.join("settings.toml"), "x = 1").unwrap();
        fs::write(v.join(".kb/owner.lock"), "").unwrap();
        fs::write(v.join(".kb/logs/a.log"), "log").unwrap();
        v
    }

    #[test]
    fn same_volume_renames() {
        let (root, to) = (temp("rename"), temp("rename-to"));
        let v = vault(&root);
        let dest = move_library(&v, &to, 0).unwrap();
        assert_eq!(dest.file_name().unwrap(), "lib");
        assert!(!v.exists() && dest.join("notes/a.md").exists() && dest.join(".kb/kb.sqlite").exists());
        _ = (fs::remove_dir_all(&root), fs::remove_dir_all(&to));
    }

    #[test]
    fn copy_path_verifies_skips_lock_and_logs_and_numbers_a_taken_name() {
        let (root, to) = (temp("copy"), temp("copy-to"));
        let v = vault(&root);
        fs::create_dir_all(to.join("lib")).unwrap();
        let dest = move_with(&v, &to, true, 0).unwrap();
        assert_eq!(dest.file_name().unwrap(), "lib 2");
        assert!(!v.exists() && !PathBuf::from(format!("{}.partial", dest.display())).exists());
        assert_eq!(fs::read_to_string(dest.join("notes/a.md")).unwrap(), "hello");
        assert!(dest.join("settings.toml").exists() && !dest.join(".kb/owner.lock").exists() && !dest.join(".kb/logs").exists());
        kb_store::backup::quick_check(&dest.join(".kb/kb.sqlite")).unwrap();
        _ = (fs::remove_dir_all(&root), fs::remove_dir_all(&to));
    }

    #[test]
    fn failed_copy_keeps_the_original_and_removes_the_partial() {
        let (root, to) = (temp("fail"), temp("fail-to"));
        let v = vault(&root);
        fs::write(v.join(".kb/kb.sqlite"), "不是数据库").unwrap();
        assert!(move_with(&v, &to, true, 0).is_err());
        assert_eq!(fs::read_to_string(v.join("notes/a.md")).unwrap(), "hello");
        assert_eq!(fs::read_dir(&to).unwrap().count(), 0, "半成品没清掉");
        _ = (fs::remove_dir_all(&root), fs::remove_dir_all(&to));
    }

    #[test]
    fn a_library_someone_else_owns_is_not_moved() {
        let (root, to) = (temp("busy"), temp("busy-to"));
        let v = vault(&root);
        let owner = kb_store::owner::take(&v).unwrap();
        assert!(move_library(&v, &to, 0).is_err());
        assert_eq!(fs::read_to_string(v.join("notes/a.md")).unwrap(), "hello");
        assert_eq!(fs::read_dir(&to).unwrap().count(), 0);
        drop(owner);
        _ = (fs::remove_dir_all(&root), fs::remove_dir_all(&to));
    }

    /// 改名失败（不是跨盘）不能退回"拷贝 + 删原库"：原库里有文件被占着，删到一半会把库毁掉。
    #[cfg(windows)]
    #[test]
    fn a_rename_error_that_is_not_cross_device_leaves_the_source_intact() {
        use std::os::windows::fs::OpenOptionsExt;
        let (root, to) = (temp("held"), temp("held-to"));
        let v = vault(&root);
        // 只许别人读、不许改名删除：挡住整个文件夹的改名，但拷贝照样读得动。
        let held = fs::OpenOptions::new().read(true).share_mode(1).open(v.join("notes/a.md")).unwrap();
        assert!(move_library(&v, &to, 0).is_err());
        assert_eq!(fs::read_to_string(v.join("notes/a.md")).unwrap(), "hello");
        assert!(v.join("settings.toml").exists() && v.join(".kb/kb.sqlite").exists());
        assert_eq!(fs::read_dir(&to).unwrap().count(), 0);
        drop(held);
        _ = (fs::remove_dir_all(&root), fs::remove_dir_all(&to));
    }

    #[test]
    fn destination_is_built_from_the_given_path_not_the_verbatim_one() {
        let (root, to) = (temp("plain"), temp("plain-to"));
        let v = vault(&root);
        let dest = destination(&v, &to).unwrap();
        assert!(!dest.to_string_lossy().starts_with(r"\\?\"), "{}", dest.display());
        _ = (fs::remove_dir_all(&root), fs::remove_dir_all(&to));
    }

    #[test]
    fn destination_inside_the_library_or_its_own_parent_is_rejected() {
        let root = temp("reject");
        let v = vault(&root);
        assert!(destination(&v, &v.join("notes")).is_err());
        assert!(destination(&v, &v).is_err());
        assert!(destination(&v, &root).is_err());
        _ = fs::remove_dir_all(&root);
    }
}
