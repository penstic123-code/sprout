//! 复习记录在 SQLite 里的读写（design/recall.md）。一次复习一行，整条存成 JSON；和会话一样只在库里，没有 Markdown。

use kb_domain::{recall::Review, Change};
use rusqlite::{params, Connection};

use crate::err::{fail, Res};

pub fn put(c: &Connection, ch: &Change) -> Res<()> {
    let run = || -> rusqlite::Result<usize> {
        Ok(match ch {
            Change::Review { after: Some(r), .. } => c
                .prepare_cached("INSERT OR REPLACE INTO review VALUES(?1,?2,?3)")?
                .execute(params![r.id.to_string(), r.node.to_string(), serde_json::to_string(r).expect("自己的类型能序列化")])?,
            Change::Review { before: Some(r), after: None } => c.prepare_cached("DELETE FROM review WHERE id=?1")?.execute([r.id.to_string()])?,
            _ => 0,
        })
    };
    run().map_err(fail)?;
    Ok(())
}

/// 每张复习过的卡最新的一条（= 它现在的记忆状态）。id 是 ULID、按时间递增，所以最大的 id 就是最新的。
pub fn latest(c: &Connection) -> Res<Vec<Review>> {
    let mut st = c.prepare("SELECT json FROM review WHERE id IN (SELECT MAX(id) FROM review GROUP BY node)").map_err(fail)?;
    let texts: Vec<String> = st.query_map([], |r| r.get(0)).map_err(fail)?.collect::<rusqlite::Result<_>>().map_err(fail)?;
    texts.iter().map(|t| serde_json::from_str(t).map_err(fail)).collect()
}
