//! 卡的 `updated` 键（design/properties.md「卡本身的键」）：卡 → 最后一次改它的操作的版本号。
//! 派生表：权威来源是 op_log（撤销也是一条新操作，所以撤销会让它前进，不会退回）。
//! 写入线程在 `Core::absorb` 里随改动写；表空了（派生版本升级、被清掉）由 `refill` 从 op_log 重算。
//! 已归档的操作（op_log 里只剩 id 和版本号）认不出改过哪张卡，这些卡没有值（查询里算缺这个键）。

use std::collections::HashMap;

use kb_domain::{Change, Id};
use rusqlite::{params, Connection};

use crate::err::{fail, Res};

pub fn put(c: &Connection, id: Id, rev: u64) -> Res<()> {
    c.prepare_cached("INSERT OR REPLACE INTO updated_index VALUES(?1,?2)").and_then(|mut s| s.execute(params![id.to_string(), rev as i64])).map_err(fail)?;
    Ok(())
}

pub fn del(c: &Connection, id: Id) -> Res<()> {
    c.prepare_cached("DELETE FROM updated_index WHERE node=?1").and_then(|mut s| s.execute([id.to_string()])).map_err(fail)?;
    Ok(())
}

pub fn load(c: &Connection) -> Res<HashMap<Id, u64>> {
    let mut st = c.prepare_cached("SELECT node, rev FROM updated_index").map_err(fail)?;
    let rows = st.query_map([], |r| Ok((r.get::<_, String>(0)?, r.get::<_, i64>(1)?))).map_err(fail)?;
    rows.map(|r| r.map_err(fail).map(|(id, rev)| (id.parse().expect("表里只写合法的 id"), rev as u64))).collect()
}

/// 表是空的就从 op_log 重算：按版本号从小到大，后改的盖掉先改的。
pub fn refill(c: &Connection) -> Res<()> {
    if !load(c)?.is_empty() {
        return Ok(());
    }
    let mut st = c.prepare("SELECT rev, forward FROM op_log ORDER BY rev").map_err(fail)?;
    let rows: Vec<(i64, String)> = st.query_map([], |r| Ok((r.get(0)?, r.get(1)?))).map_err(fail)?.collect::<Result<_, _>>().map_err(fail)?;
    for (rev, forward) in rows {
        for ch in serde_json::from_str::<Vec<Change>>(&forward).map_err(fail)? {
            if let Change::Note { before, after } = ch {
                match after {
                    Some(n) => put(c, n.node.id, rev as u64)?,
                    None => del(c, before.expect("删除必有改前").node.id)?,
                }
            }
        }
    }
    Ok(())
}
