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

/// 打开并检查。上次正常关闭（见 `was_clean`）只核对文件头：魔数对、文件不比头里记的页数短，十万卡的库也是毫秒级；
/// 否则做 quick_check（要扫整个库，225 MB 约 1.7 秒，不核对索引内容，够识别截断和乱字节）。
/// 只看文件头不够的另一半（某页里面是乱字节）留给 SQLite 读到那一页时自己报 Corrupt。
fn open_checked(path: &Path) -> rusqlite::Result<Connection> {
    let conn = Connection::open(path)?;
    let verdict = if was_clean(&conn, path)? && header_ok(path) {
        "ok".to_string()
    } else {
        conn.query_row("PRAGMA quick_check", [], |r| r.get(0))?
    };
    if verdict != "ok" {
        return Err(corrupt(verdict));
    }
    Ok(conn)
}

fn corrupt(why: String) -> rusqlite::Error {
    rusqlite::Error::SqliteFailure(rusqlite::ffi::Error::new(rusqlite::ffi::SQLITE_CORRUPT), Some(why))
}

/// 上次是正常关闭：meta 里有关库时记的 clean = 1，且没有 -wal 文件。
/// 只看标记不够：两个进程（界面和 kb-cli）同时开着时，先关的那个会记上标记，后一个再崩也看不出来；
/// 而只要还有连接开着、或者有连接没正常关，-wal 就在（最后一个连接正常关时 SQLite 才删它）。
/// 读不出标记（新库、旧库没这一行）算没正常关；读的时候报损坏照样报出去。
fn was_clean(conn: &Connection, path: &Path) -> rusqlite::Result<bool> {
    let mut wal = path.as_os_str().to_owned();
    wal.push("-wal");
    if Path::new(&wal).exists() {
        return Ok(false);
    }
    match conn.query_row("SELECT v FROM meta WHERE k='clean'", [], |r| r.get::<_, i64>(0)) {
        Ok(v) => Ok(v == 1),
        Err(e) if is_damage(&e) => Err(e),
        Err(_) => Ok(false),
    }
}

/// 文件头（SQLite 文件格式第 1.3 节）：前 16 字节是魔数；16 起两字节页大小（1 表示 65536），28 起四字节页数，
/// 页数只在 92 起的"有效版本号"等于 24 起的修改计数时可信。截断的文件比页数乘页大小短。
fn header_ok(path: &Path) -> bool {
    let Ok(mut f) = fs::File::open(path) else { return false };
    let mut h = [0u8; 100];
    if std::io::Read::read_exact(&mut f, &mut h).is_err() || &h[..16] != b"SQLite format 3\0" {
        return false;
    }
    let be = |at: usize| u32::from_be_bytes([h[at], h[at + 1], h[at + 2], h[at + 3]]) as u64;
    let page = match u16::from_be_bytes([h[16], h[17]]) {
        1 => 65536,
        p => p as u64,
    };
    let len = f.metadata().map_or(0, |m| m.len());
    be(92) != be(24) || len >= page * be(28)
}

/// 打开后（检查过了）：清掉正常关闭的标记，这次要是崩了，下次打开就做完整检查。
pub fn opened(conn: &Connection) -> Res<()> {
    conn.execute("INSERT OR REPLACE INTO meta VALUES('clean',0)", []).map(|_| ()).map_err(fail)
}

/// 关库前最后一步：记上正常关闭。
pub fn closing(conn: &Connection) -> Res<()> {
    conn.execute("INSERT OR REPLACE INTO meta VALUES('clean',1)", []).map(|_| ()).map_err(fail)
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
