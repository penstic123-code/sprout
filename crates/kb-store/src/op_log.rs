//! `op_log` 表的读写：操作日志（plan.md 3.3、4.2）。

use kb_domain::{invert_all, Change, OpRecord, OpStatus, Operation};
use rusqlite::{params, Connection, Row};

use crate::err::{fail, Res};

fn word<T: serde::Serialize>(v: &T) -> String {
    serde_json::to_value(v).expect("枚举必能转 JSON").as_str().expect("枚举序列化成字符串").to_string()
}

fn from_word<T: serde::de::DeserializeOwned>(s: String) -> Res<T> {
    serde_json::from_value(serde_json::Value::String(s)).map_err(fail)
}

pub fn insert(c: &Connection, rev: u64, op: &Operation) -> Res<()> {
    let forward = serde_json::to_string(&op.changes).map_err(fail)?;
    let inverse = serde_json::to_string(&invert_all(&op.changes)).map_err(fail)?;
    c.prepare_cached("INSERT INTO op_log VALUES(?1,?2,?3,?4,?5,'pending',?6,?7)")
        .and_then(|mut s| s.execute(params![rev as i64, op.id, word(&op.actor), op.session, op.undoes, forward, inverse]))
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
    Ok((|| {
        Ok(OpRecord {
            rev: rev as u64,
            status: from_word(status)?,
            op: Operation {
                id,
                actor: from_word(actor)?,
                session,
                expected_rev: None,
                undoes,
                changes: serde_json::from_str::<Vec<Change>>(&forward).map_err(fail)?,
            },
        })
    })())
}

fn query(c: &Connection, filter: &str, arg: &dyn rusqlite::ToSql) -> Res<Vec<OpRecord>> {
    let mut st = c.prepare_cached(&format!("SELECT {COLS} FROM op_log WHERE {filter} ORDER BY rev")).map_err(fail)?;
    let rows = st.query_map([arg], record).map_err(fail)?;
    rows.map(|r| r.map_err(fail)?).collect()
}

pub fn get(c: &Connection, id: &str) -> Res<Option<OpRecord>> {
    Ok(query(c, "id=?1", &id)?.into_iter().next())
}

pub fn after(c: &Connection, rev: u64) -> Res<Vec<OpRecord>> {
    query(c, "rev>?1", &(rev as i64))
}

pub fn pending(c: &Connection) -> Res<Vec<OpRecord>> {
    query(c, "status=?1", &"pending")
}
