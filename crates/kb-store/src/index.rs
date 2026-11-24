//! 从笔记解析出的索引：node_index、edge_index、fts。可清空重建。
//! 语句都用 prepare_cached：同一条 SQL 只编译一次。

use std::collections::HashMap;

use kb_domain::{Id, Note, RelationKind};
use rusqlite::{params, Connection, Result};

/// 每篇已索引笔记的戳（id -> 戳）：戳没变就不用重写它的索引。
pub fn stamps(c: &Connection) -> Result<HashMap<String, String>> {
    c.prepare_cached("SELECT id, stamp FROM node_index")?.query_map([], |r| Ok((r.get(0)?, r.get(1)?)))?.collect()
}

pub fn del(c: &Connection, id: Id) -> Result<()> {
    let id = id.to_string();
    // 先删 fts：它靠 node_index 的 rowid 找到自己那一行。
    c.prepare_cached("DELETE FROM fts WHERE rowid=(SELECT rowid FROM node_index WHERE id=?1)")?.execute([&id])?;
    c.prepare_cached("DELETE FROM node_index WHERE id=?1")?.execute([&id])?;
    c.prepare_cached("DELETE FROM edge_index WHERE src=?1")?.execute([&id])?;
    Ok(())
}

/// `links`：双链目标和解析出的笔记。`edge_index.dst` 都存 id；没解析出的记成 `pending`，目标标题放 `ty`。
pub fn put(c: &Connection, note: &Note, path: &str, stamp: &str, links: &[(String, Option<Id>)]) -> Result<()> {
    let n = &note.node;
    del(c, n.id)?;
    let id = n.id.to_string();
    let status = serde_json::to_value(n.status).expect("枚举必能转 JSON");
    let row = c.prepare_cached("INSERT INTO node_index VALUES(?1,?2,?3,?4,?5,?6)")?.insert(params![id, n.title, n.kind, status.as_str(), path, stamp])?;
    let mut edge = c.prepare_cached("INSERT INTO edge_index VALUES(?1,?2,?3,?4)")?;
    for (target, to) in links {
        match to {
            Some(to) => edge.execute(params![id, "reference", "", to.to_string()])?,
            None => edge.execute(params![id, "pending", target, ""])?,
        };
    }
    for r in &note.relations {
        let (kind, ty) = match &r.kind {
            RelationKind::Semantic(t) => ("semantic", t.as_str()),
            _ => ("contains", ""),
        };
        edge.execute(params![id, kind, ty, r.to.to_string()])?;
    }
    c.prepare_cached("INSERT INTO fts(rowid,id,title,body) VALUES(?1,?2,?3,?4)")?.execute(params![row, id, spaced(&n.title), spaced(&n.body)])?;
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
    let mut st = c.prepare_cached("SELECT id FROM fts WHERE fts MATCH ?1 ORDER BY rank LIMIT ?2")?;
    let ids = st.query_map(params![phrase, limit as i64], |r| r.get::<_, String>(0))?;
    Ok(ids.filter_map(|s| s.ok()?.parse().ok()).collect())
}
