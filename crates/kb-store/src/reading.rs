//! 读到哪 reading（design/reading.md 第 3 节）：一本书一行，position 是页码或 CFI 的文本。
//! 权威表但丢了无妨（只是回到第一页）；写在写入线程上，读走只读连接；不进操作日志、不可撤销。

use kb_domain::Id;
use rusqlite::{params, Connection, Result};

/// 全部读过的书，最近记的在前。书的 id 认不出的行跳过。
pub fn all(c: &Connection) -> Result<Vec<(Id, String)>> {
    let mut q = c.prepare_cached("SELECT book, position FROM reading ORDER BY at DESC, rowid DESC")?;
    let rows = q.query_map([], |r| Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?)))?;
    rows.filter_map(|r| r.map(|(book, at)| book.parse().ok().map(|id| (id, at))).transpose()).collect()
}

/// `at` 是 UTC 文本，写入时盖章。
pub fn set(c: &Connection, book: Id, position: &str) -> Result<()> {
    c.prepare_cached("INSERT OR REPLACE INTO reading VALUES(?1,?2,datetime('now'))")?.execute(params![book.to_string(), position])?;
    Ok(())
}
