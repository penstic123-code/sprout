//! 读到哪 reading（design/reading.md 第 3 节）：一本书一行，position 是页码或 CFI 的文本。
//! 权威表但丢了无妨（只是回到第一页）；写在写入线程上，读走只读连接；不进操作日志、不可撤销。

use kb_domain::Id;
use rusqlite::{params, Connection, OptionalExtension, Result};

pub fn get(c: &Connection, book: Id) -> Result<Option<String>> {
    c.prepare_cached("SELECT position FROM reading WHERE book=?1")?.query_row([book.to_string()], |r| r.get(0)).optional()
}

/// `at` 是 UTC 文本，写入时盖章。
pub fn set(c: &Connection, book: Id, position: &str) -> Result<()> {
    c.prepare_cached("INSERT OR REPLACE INTO reading VALUES(?1,?2,datetime('now'))")?.execute(params![book.to_string(), position])?;
    Ok(())
}
