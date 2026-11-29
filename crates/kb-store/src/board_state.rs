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
    rows(c, "SELECT json FROM bend")
}

fn rows<T: serde::de::DeserializeOwned>(c: &Connection, sql: &str) -> Res<Vec<T>> {
    let mut st = c.prepare(sql).map_err(fail)?;
    let texts: Vec<String> = st.query_map([], |r| r.get(0)).map_err(fail)?.collect::<rusqlite::Result<_>>().map_err(fail)?;
    let mut out = Vec::with_capacity(texts.len());
    for t in &texts {
        match serde_json::from_str(t) {
            Ok(v) => out.push(v),
            Err(e) => eprintln!("跳过无法反序列化的行（{sql}）：{e}"),
        }
    }
    Ok(out)
}
