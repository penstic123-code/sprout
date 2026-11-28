//! `op_log` 表的读写：操作日志（plan.md 3.3、4.2）。

use kb_domain::{Actor, Change, OpRecord, OpStatus, Operation};
use rusqlite::{params, Connection, OptionalExtension, Row};

use crate::err::{fail, Res};

/// 撤销、重做、历史回放碰到检查点之前的版本时的错误（命令层原样转给调用方）。
const ARCHIVED: &str = "太久以前的操作，已归档";

/// 检查点：版本号不大于它的完整记录已归档。
fn floor(c: &Connection) -> Res<u64> {
    c.query_row("SELECT v FROM meta WHERE k='op_floor'", [], |r| r.get::<_, i64>(0)).map(|v| v as u64).map_err(fail)
}

fn word<T: serde::Serialize>(v: &T) -> String {
    serde_json::to_value(v).expect("枚举必能转 JSON").as_str().expect("枚举序列化成字符串").to_string()
}

fn from_word_or<T: serde::de::DeserializeOwned>(s: String, fallback: T, label: &str) -> T {
    serde_json::from_value(serde_json::Value::String(s.clone())).unwrap_or_else(|_| {
        eprintln!("未知操作日志 {label}（已降级）：{s}");
        fallback
    })
}

pub fn insert(c: &Connection, rev: u64, op: &Operation) -> Res<()> {
    let forward = serde_json::to_string(&op.changes).map_err(fail)?;
    // inverse 列写空串：撤销时从 forward 现算逆操作（kb_domain::invert_all），没人读这一列；列留着免得迁移表结构。
    c.prepare_cached("INSERT INTO op_log VALUES(?1,?2,?3,?4,?5,'pending',?6,'')")
        .and_then(|mut s| s.execute(params![rev as i64, op.id, word(&op.actor), op.session, op.undoes, forward]))
        .map_err(fail)?;
    Ok(())
}

pub fn mark_rev(c: &Connection, rev: u64, status: OpStatus) -> Res<()> {
    c.prepare_cached("UPDATE op_log SET status=?2 WHERE rev=?1").and_then(|mut s| s.execute(params![rev as i64, word(&status)])).map_err(fail)?;
    Ok(())
}

pub fn mark_id(c: &Connection, id: &str, status: OpStatus) -> Res<()> {
    c.prepare_cached("UPDATE op_log SET status=?2 WHERE id=?1").and_then(|mut s| s.execute(params![id, word(&status)])).map_err(fail)?;
    Ok(())
}

const COLS: &str = "rev,id,actor,session,undoes,status,forward";

fn record(r: &Row) -> rusqlite::Result<Res<OpRecord>> {
    let (rev, id, actor, session, undoes, status, forward): (i64, String, String, Option<String>, Option<String>, String, String) =
        (r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?, r.get(4)?, r.get(5)?, r.get(6)?);
    Ok(Ok(OpRecord {
        rev: rev as u64,
        status: from_word_or(status, OpStatus::Done, "status"),
        op: Operation {
            id,
            actor: from_word_or(actor, Actor::Ai, "actor"),
            session,
            expected_rev: None,
            undoes,
            changes: parse_changes(&forward),
        },
    }))
}

fn query(c: &Connection, filter: &str, arg: &dyn rusqlite::ToSql) -> Res<Vec<OpRecord>> {
    let mut st = c.prepare_cached(&format!("SELECT {COLS} FROM op_log WHERE {filter} ORDER BY rev")).map_err(fail)?;
    let rows = st.query_map([arg], record).map_err(fail)?;
    rows.map(|r| r.map_err(fail)?).collect()
}

/// 这个操作 id 做过没有、落在哪个版本：日志里有或已归档都算（`apply` 靠它让重复提交当成做过，投递口依赖这一点）。
pub fn done_rev(c: &Connection, id: &str) -> Res<Option<u64>> {
    if let Some(r) = query(c, "id=?1", &id)?.into_iter().next() {
        return Ok(Some(r.rev));
    }
    c.prepare_cached("SELECT rev FROM op_archive WHERE id=?1").and_then(|mut s| s.query_row([id], |r| r.get::<_, i64>(0)).optional()).map(|v| v.map(|v| v as u64)).map_err(fail)
}

/// 取一条操作的完整记录（撤销、重做用）；已归档的报错。
pub fn get(c: &Connection, id: &str) -> Res<Option<OpRecord>> {
    if let Some(r) = query(c, "id=?1", &id)?.into_iter().next() {
        return Ok(Some(r));
    }
    let archived = c.prepare_cached("SELECT 1 FROM op_archive WHERE id=?1").and_then(|mut s| s.exists([id])).map_err(fail)?;
    if archived {
        return Err(fail(ARCHIVED));
    }
    Ok(None)
}

/// 版本号大于 `rev` 的操作。`rev` 在检查点之前时，中间的记录已经没了，给出的结果会缺东西，所以报错。
pub fn after(c: &Connection, rev: u64) -> Res<Vec<OpRecord>> {
    if rev < floor(c)? {
        return Err(fail(ARCHIVED));
    }
    query(c, "rev>?1", &(rev as i64))
}

/// 归档一批（最多 `batch` 条）：只留最近 `keep` 条，绝不动 pending 或认不出的状态（保留原行，不悄悄删掉）。
/// 完整记录删掉、id 和版本号进 `op_archive`，检查点前移。返回是否做了事（调用方可以接着再来一批）。
/// 分批是为了每次事务很短，不挡住写入线程上排队的写入。
pub fn archive(c: &Connection, keep: u64, batch: u64) -> Res<bool> {
    let newest: i64 = c.query_row("SELECT COALESCE(MAX(rev),0) FROM op_log", [], |r| r.get(0)).map_err(fail)?;
    let first_keep: i64 = c.query_row("SELECT COALESCE(MIN(rev),?1+1) FROM op_log WHERE status NOT IN ('done','undone')", [newest], |r| r.get(0)).map_err(fail)?;
    let cut = (newest - keep as i64).min(first_keep - 1);
    let Some(top): Option<i64> = c
        .query_row("SELECT MAX(rev) FROM (SELECT rev FROM op_log WHERE rev<=?1 ORDER BY rev LIMIT ?2)", params![cut, batch as i64], |r| r.get(0))
        .map_err(fail)?
    else {
        return Ok(false);
    };
    c.execute("INSERT INTO op_archive SELECT id, rev FROM op_log WHERE rev<=?1", [top]).map_err(fail)?;
    c.execute("DELETE FROM op_log WHERE rev<=?1", [top]).map_err(fail)?;
    c.execute("UPDATE meta SET v=?1 WHERE k='op_floor'", [top]).map_err(fail)?;
    Ok(true)
}

pub fn pending(c: &Connection) -> Res<Vec<OpRecord>> {
    query(c, "status=?1", &"pending")
}

/// 解析 op_log 里一条操作的 changes：快路径直接反序列化；若遇到别的分支（如 paperdesk）写入的未知状态（trashed）、无 at 的 bend 或未知枚举变体，
/// 逐条降级或日志跳过，免得阻塞启动恢复或历史回放。
fn parse_changes(forward: &str) -> Vec<Change> {
    if let Ok(list) = serde_json::from_str::<Vec<Change>>(forward) {
        return list;
    }
    let items: Vec<serde_json::Value> = match serde_json::from_str(forward) {
        Ok(v) => v,
        Err(e) => {
            eprintln!("跳过损坏的操作日志 forward JSON：{e}");
            return Vec::new();
        }
    };
    let mut out = Vec::with_capacity(items.len());
    for mut item in items {
        if let Some(bend) = item.get("Bend") {
            let no_at = |s: &str| bend.get(s).is_some_and(|v| v.is_object() && v.get("at").is_none_or(serde_json::Value::is_null));
            if no_at("before") || no_at("after") {
                continue;
            }
        }
        if let Some(note) = item.get_mut("Note").and_then(serde_json::Value::as_object_mut) {
            for side in ["before", "after"] {
                if let Some(st) = note.get_mut(side).and_then(|v| v.get_mut("node")).and_then(|v| v.get_mut("status")) {
                    let known = st.as_str().is_some_and(|s| matches!(s, "draft" | "confirmed"))
                        || st.as_object().is_some_and(|m| m.contains_key("merged") || m.contains_key("superseded"));
                    if !known {
                        *st = serde_json::Value::String("draft".into());
                    }
                }
            }
        }
        match serde_json::from_value(item) {
            Ok(c) => out.push(c),
            Err(e) => eprintln!("跳过无法反序列化的操作日志变更：{e}"),
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn forward_compat_unknown_op_status_actor_and_change_do_not_block() {
        assert_eq!(from_word_or("future_status".into(), OpStatus::Done, "status"), OpStatus::Done);
        assert_eq!(from_word_or("future_actor".into(), Actor::Ai, "actor"), Actor::Ai);
        let raw = r#"[{"UnknownFutureChange":{"x":1}},{"Bend":{"before":null,"after":null}}]"#;
        let parsed = parse_changes(raw);
        assert_eq!(parsed.len(), 1, "跳过未知变更变体，保留可识别变体");
    }
}
