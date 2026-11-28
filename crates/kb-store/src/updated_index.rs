//! 卡的 `updated` 键（design/properties.md「卡本身的键」）：卡 → 最后一次改它的操作的版本号。
//! 派生表：权威来源是 op_log（撤销也是一条新操作，所以撤销会让它前进，不会退回）。
//! 写入线程在 `Core::absorb` 里随改动写；派生表重建后由 `refill` 从 op_log 重算一次，重算过记在 meta 的 `updated_filled`
//! （派生表整组丢掉时 schema.rs 连这个标记一起清掉），所以平常打开不再碰 op_log。
//! 已归档的操作（op_log 里只剩 id 和版本号）认不出改过哪张卡，这些卡没有值（查询里算缺这个键）。

use std::collections::HashMap;

use kb_domain::Id;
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

/// 还没重算过就从 op_log 重算：按版本号从小到大，后改的盖掉先改的。调用方包事务，标记和表一起落盘。
pub fn refill(c: &Connection) -> Res<()> {
    let done: bool = c.query_row("SELECT EXISTS(SELECT 1 FROM meta WHERE k='updated_filled')", [], |r| r.get(0)).map_err(fail)?;
    if done {
        return Ok(());
    }
    let mut st = c.prepare("SELECT rev, forward FROM op_log ORDER BY rev").map_err(fail)?;
    let rows: Vec<(i64, String)> = st.query_map([], |r| Ok((r.get(0)?, r.get(1)?))).map_err(fail)?.collect::<Result<_, _>>().map_err(fail)?;
    for (rev, forward) in rows {
        let list: Vec<serde_json::Value> = serde_json::from_str(&forward).map_err(fail)?;
        for ch in &list {
            if let Some((id, alive)) = note_change(ch) {
                if alive { put(c, id, rev as u64)? } else { del(c, id)? }
            }
        }
    }
    c.execute("INSERT INTO meta VALUES('updated_filled', 1)", []).map_err(fail)?;
    Ok(())
}

/// 从 op_log 的一条 Change JSON 里只抽 `Note` 的 id（改后存在 = 更新，只有改前 = 删除）。
/// 不整条反序列化 `kb_domain::Change`：库里可能混有别的分支（如 paperdesk 的 `trashed` 状态）写过的历史记录，重算 updated 派生表时不该被不认识的新枚举值挡住启动。
fn note_change(v: &serde_json::Value) -> Option<(Id, bool)> {
    let note = v.get("Note")?;
    let id = |side: &str| note.get(side)?.get("node")?.get("id")?.as_str()?.parse().ok();
    if let Some(id) = id("after") { Some((id, true)) } else { Some((id("before")?, false)) }
}
