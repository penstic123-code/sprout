//! 从笔记解析出的索引：node_index、edge_index、fts。可清空重建。

use kb_domain::{link, Id, Note, RelationKind};
use rusqlite::{params, Connection, Result};

pub fn clear(c: &Connection) -> Result<()> {
    c.execute_batch("DELETE FROM node_index; DELETE FROM edge_index; DELETE FROM fts;")
}

pub fn del(c: &Connection, id: Id) -> Result<()> {
    let id = id.to_string();
    c.execute("DELETE FROM node_index WHERE id=?1", [&id])?;
    c.execute("DELETE FROM edge_index WHERE src=?1", [&id])?;
    c.execute("DELETE FROM fts WHERE id=?1", [&id])?;
    Ok(())
}

pub fn put(c: &Connection, note: &Note, path: &str) -> Result<()> {
    let n = &note.node;
    del(c, n.id)?;
    let id = n.id.to_string();
    let status = serde_json::to_value(n.status).expect("枚举必能转 JSON");
    c.execute("INSERT INTO node_index VALUES(?1,?2,?3,?4,?5)", params![id, n.title, n.kind, status.as_str(), path])?;
    for t in link::titles(&n.body) {
        c.execute("INSERT INTO edge_index VALUES(?1,'reference','',?2)", params![id, t])?;
    }
    for r in &note.relations {
        let (kind, ty) = match &r.kind {
            RelationKind::Semantic(t) => ("semantic", t.as_str()),
            _ => ("contains", ""),
        };
        c.execute("INSERT INTO edge_index VALUES(?1,?2,?3,?4)", params![id, kind, ty, r.to.to_string()])?;
    }
    c.execute("INSERT INTO fts VALUES(?1,?2,?3)", params![id, spaced(&n.title), spaced(&n.body)])?;
    Ok(())
}

/// FTS5 自带分词不切中文，所以汉字之间插空格，每个字当一个词；查询按短语匹配，任意长度都能搜。
fn spaced(s: &str) -> String {
    let mut out = String::with_capacity(s.len() * 2);
    for c in s.chars() {
        let cjk = matches!(c as u32, 0x3400..=0x9FFF | 0xF900..=0xFAFF | 0x20000..=0x2FFFF);
        if cjk {
            out.push(' ');
        }
        out.push(c);
        if cjk {
            out.push(' ');
        }
    }
    out
}

pub fn search(c: &Connection, query: &str, limit: usize) -> Result<Vec<Id>> {
    let words = spaced(query);
    let words = words.trim();
    if words.is_empty() {
        return Ok(Vec::new());
    }
    let phrase = format!("\"{}\"", words.replace('"', "\"\""));
    let mut st = c.prepare("SELECT id FROM fts WHERE fts MATCH ?1 ORDER BY rank LIMIT ?2")?;
    let ids = st.query_map(params![phrase, limit as i64], |r| r.get::<_, String>(0))?;
    Ok(ids.filter_map(|s| s.ok()?.parse().ok()).collect())
}
