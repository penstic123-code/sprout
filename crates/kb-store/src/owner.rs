//! 库的主人锁：同一时刻只有一个进程拥有一个知识库（docs/decisions.md 2026-11-26「一个库一个主人」）。
//! 锁是 `.kb/owner.lock` 上的系统文件锁（Windows 的 LockFileEx）：拿着文件句柄就占着，进程退出或崩溃时系统自动放开，
//! 不会留下要人清理的"死锁文件"。文件本身没有内容，只当锁用。

use std::{
    fs::{self, File, OpenOptions, TryLockError},
    path::Path,
};

use kb_domain::StoreError;

use crate::err::{fail, Res};

/// 拿到锁就返回它（丢掉 = 放开）；别的进程占着回 `StoreError::Busy`。
/// 同一进程里第二次打开同一个库也是 Busy：锁跟句柄走，不跟进程。
pub fn take(vault: &Path) -> Res<File> {
    let dir = vault.join(".kb");
    fs::create_dir_all(&dir).map_err(fail)?;
    let file = OpenOptions::new().read(true).write(true).create(true).truncate(false).open(dir.join("owner.lock")).map_err(fail)?;
    match file.try_lock() {
        Ok(()) => Ok(file),
        Err(TryLockError::WouldBlock) => Err(StoreError::Busy),
        Err(TryLockError::Error(e)) => Err(fail(e)),
    }
}
