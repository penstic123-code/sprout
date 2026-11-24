//! 组件和笔迹在 SQLite 里的读写（design/data.md 3.3 `component`、`stroke` 表）。
//! 两者都整条存成 JSON：组件的数据本来就是 kind + JSON；笔迹是一串点，不需要按列查。

use kb_domain::{Change, Component, Stroke};
use rusqlite::{params, Connection};

use crate::err::{fail, Res};

pub fn put(c: &Connection, ch: &Change) -> Res<()> {
    let run = || -> rusqlite::Result<usize> {
        Ok(match ch {
            Change::Component { after: Some(x), .. } => c.prepare_cached("INSERT OR REPLACE INTO component VALUES(?1,?2,?3,?4)")?.execute(params![x.id.to_string(), x.kind, x.region.to_string(), json(x)])?,
            Change::Component { before: Some(x), after: None } => c.prepare_cached("DELETE FROM component WHERE id=?1")?.execute([x.id.to_string()])?,
            Change::Stroke { after: Some(x), .. } => c.prepare_cached("INSERT OR REPLACE INTO stroke VALUES(?1,?2,?3)")?.execute(params![x.id.to_string(), x.region.to_string(), json(x)])?,
            Change::Stroke { before: Some(x), after: None } => c.prepare_cached("DELETE FROM stroke WHERE id=?1")?.execute([x.id.to_string()])?,
            _ => 0,
        })
    };
    run().map_err(fail)?;
    Ok(())
}

pub fn components(c: &Connection) -> Res<Vec<Component>> {
    rows(c, "SELECT json FROM component ORDER BY id")
}

pub fn strokes(c: &Connection) -> Res<Vec<Stroke>> {
    rows(c, "SELECT json FROM stroke ORDER BY id")
}

fn rows<T: serde::de::DeserializeOwned>(c: &Connection, sql: &str) -> Res<Vec<T>> {
    let mut st = c.prepare(sql).map_err(fail)?;
    let texts: Vec<String> = st.query_map([], |r| r.get(0)).map_err(fail)?.collect::<rusqlite::Result<_>>().map_err(fail)?;
    texts.iter().map(|t| serde_json::from_str(t).map_err(fail)).collect()
}

/// 自己的类型，序列化不会失败。
fn json<T: serde::Serialize>(v: &T) -> String {
    serde_json::to_string(v).expect("自己的类型能序列化")
}
