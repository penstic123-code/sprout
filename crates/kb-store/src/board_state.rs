//! 从 SQLite 读组件、笔迹和线的弯法（写在 persist.rs；design/data.md 3.3 `component`、`stroke` 表）。
//! 两者都整条存成 JSON：组件的数据本来就是 kind + JSON；笔迹是一串点，不需要按列查。

use kb_domain::{Bend, Component, Stroke};
use rusqlite::Connection;

use crate::err::{fail, Res};

pub fn components(c: &Connection) -> Res<Vec<Component>> {
    rows(c, "SELECT json FROM component ORDER BY id")
}

pub fn strokes(c: &Connection) -> Res<Vec<Stroke>> {
    rows(c, "SELECT json FROM stroke ORDER BY id")
}

pub fn bends(c: &Connection) -> Res<Vec<Bend>> {
    let mut st = c.prepare("SELECT json FROM bend").map_err(fail)?;
    let texts: Vec<String> = st.query_map([], |r| r.get(0)).map_err(fail)?.collect::<rusqlite::Result<_>>().map_err(fail)?;
    let mut out = Vec::with_capacity(texts.len());
    for t in &texts {
        let v: serde_json::Value = serde_json::from_str(t).map_err(fail)?;
        // 别的分支（如 paperdesk）把只改了线型/线色、没弯过的线也写进 bend 表（没有 at 字段）：主分支没有线型，跳过。
        if v.get("at").is_none_or(serde_json::Value::is_null) {
            continue;
        }
        out.push(serde_json::from_value(v).map_err(fail)?);
    }
    Ok(out)
}

fn rows<T: serde::de::DeserializeOwned>(c: &Connection, sql: &str) -> Res<Vec<T>> {
    let mut st = c.prepare(sql).map_err(fail)?;
    let texts: Vec<String> = st.query_map([], |r| r.get(0)).map_err(fail)?.collect::<rusqlite::Result<_>>().map_err(fail)?;
    texts.iter().map(|t| serde_json::from_str(t).map_err(fail)).collect()
}
