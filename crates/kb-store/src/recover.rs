//! 打开数据库：文件坏了或丢了就从 Markdown 重建（design/data.md「损坏和丢失」）。
//! 坏文件改名留着（不删）；能从 Markdown 回来的（笔记、关系、索引）下次 rebuild 填回，
//! 只在 SQLite 里的（白板位置、笔迹、会话、操作日志）回不来，由调用方照 `Recovery` 告诉用户。

use std::{
    fs,
    path::{Path, PathBuf},
    time::{SystemTime, UNIX_EPOCH},
};

use rusqlite::{Connection, ErrorCode};

use crate::err::{fail, Res};

/// 这次打开丢掉了 SQLite 里的状态。
#[derive(Clone, Debug)]
pub struct Recovery {
    /// 坏文件改名后的位置；None = 数据库文件原本就不在了（被删）。
    pub kept: Option<PathBuf>,
}

/// SQLite 报的"文件本身有问题"：不是数据库、结构坏了、读到一半文件没了。别的错（被锁、没权限）不是损坏，不能把库挪走。
fn is_damage(e: &rusqlite::Error) -> bool {
    const SHORT_READ: i32 = 522; // SQLITE_IOERR_SHORT_READ：文件被截短
    match e {
        rusqlite::Error::SqliteFailure(f, _) => matches!(f.code, ErrorCode::DatabaseCorrupt | ErrorCode::NotADatabase) || f.extended_code == SHORT_READ,
        _ => false,
    }
}

/// 打开并检查；检查只做 quick_check（不核对索引内容，够识别截断和乱字节）。
fn open_checked(path: &Path) -> rusqlite::Result<Connection> {
    let conn = Connection::open(path)?;
    let verdict: String = conn.query_row("PRAGMA quick_check", [], |r| r.get(0))?;
    if verdict != "ok" {
        return Err(rusqlite::Error::SqliteFailure(rusqlite::ffi::Error::new(rusqlite::ffi::SQLITE_CORRUPT), Some(verdict)));
    }
    Ok(conn)
}

/// 打开 `path` 的数据库。坏了就改名留着、开一个新的空库；返回连接和（丢过东西时的）说明。
/// `has_notes`：notes 文件夹里有笔记——库文件不在却有笔记，也算丢过东西。
pub fn open(path: &Path, has_notes: bool) -> Res<(Connection, Option<Recovery>)> {
    let existed = path.exists();
    match open_checked(path) {
        Ok(conn) => Ok((conn, (!existed && has_notes).then_some(Recovery { kept: None }))),
        Err(e) if is_damage(&e) => {
            let kept = quarantine(path)?;
            Ok((Connection::open(path).map_err(fail)?, Some(Recovery { kept: Some(kept) })))
        }
        Err(e) => Err(fail(e)),
    }
}

/// 数据库文件和它的 -wal、-shm 一起改名成 `kb.sqlite.broken-<秒>`。
fn quarantine(path: &Path) -> Res<PathBuf> {
    let secs = SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| d.as_secs());
    let named = |suffix: &str| {
        let mut s = path.as_os_str().to_owned();
        s.push(suffix);
        PathBuf::from(s)
    };
    let kept = named(&format!(".broken-{secs}"));
    for ext in ["", "-wal", "-shm"] {
        let from = named(ext);
        if from.exists() {
            fs::rename(&from, named(&format!(".broken-{secs}{ext}"))).map_err(fail)?;
        }
    }
    Ok(kept)
}
