//! 短编号表 short_id（design/tokens.md 第 4 节）：全库一张，同一个 id 永远是同一个号。
//! AUTOINCREMENT 保证号码只增不复用；分配（`assign`）在写入线程上，读（`find`、`long`）走只读连接。
//! 不进操作日志，不可重建：库丢了，会话也一起丢了，旧号码不会再出现在任何历史里。

use kb_domain::Id;
use rusqlite::{Connection, OptionalExtension, Result};

/// 已有的号码；没分配过的是 None。
pub fn find(c: &Connection, ids: &[Id]) -> Result<Vec<Option<u32>>> {
    let mut q = c.prepare_cached("SELECT n FROM short_id WHERE id = ?1")?;
    ids.iter().map(|id| q.query_row([id.to_string()], |r| r.get(0)).optional()).collect()
}

/// 没有号的 id 依次分配新号，返回每个 id 的号（写入线程调用）。
pub fn assign(c: &Connection, ids: &[Id]) -> Result<Vec<u32>> {
    let mut put = c.prepare_cached("INSERT OR IGNORE INTO short_id(id) VALUES(?1)")?;
    for id in ids {
        put.execute([id.to_string()])?;
    }
    find(c, ids).map(|ns| ns.into_iter().map(|n| n.expect("刚插入过")).collect())
}

pub fn long(c: &Connection, n: u32) -> Result<Option<Id>> {
    let s: Option<String> = c.prepare_cached("SELECT id FROM short_id WHERE n = ?1")?.query_row([n], |r| r.get(0)).optional()?;
    Ok(s.map(|s| s.parse().expect("表里只写合法的 id")))
}
