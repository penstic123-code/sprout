//! 要点表 gist（design/tokens.md 第 6 节）：每张卡一行一句话，只给 AI 看。
//! 派生但重写要花钱，所以不跟 `derived` 重建，自己一把版本键（schema.rs）。写在写入线程上，读走只读连接；不进操作日志、不可撤销。

use kb_domain::Id;
use rusqlite::{params, Connection, OptionalExtension, Result};

/// 哈希和 `hash` 一致才返回：读要点只有这一个入口，过期的拿不出来。
pub fn get(c: &Connection, id: Id, hash: u64) -> Result<Option<String>> {
    c.prepare_cached("SELECT text FROM gist WHERE id=?1 AND hash=?2")?.query_row(params![id.to_string(), hash as i64], |r| r.get(0)).optional()
}

/// 每张卡一行整行换掉，再删 `remove`。
pub fn put(c: &Connection, put: &[(Id, u64, String, String)], remove: &[Id]) -> Result<()> {
    let mut del = c.prepare_cached("DELETE FROM gist WHERE id=?1")?;
    for id in remove {
        del.execute([id.to_string()])?;
    }
    let mut ins = c.prepare_cached("INSERT OR REPLACE INTO gist(id, hash, model, text) VALUES(?1,?2,?3,?4)")?;
    for (id, hash, model, text) in put {
        ins.execute(params![id.to_string(), *hash as i64, model, text])?;
    }
    Ok(())
}
