//! 从笔记解析出的索引：node_index、edge_index、fts（附件文字的 attach_index、fts_file 在 attach_index.rs）。可清空重建。
//! 语句都用 prepare_cached：同一条 SQL 只编译一次。

use std::{
    collections::{HashMap, HashSet},
    path::Path,
};

use kb_domain::{Id, Note, RelationKind};
use rusqlite::{params, Connection, Result};

/// 每篇已索引笔记的戳（id -> 戳）：戳没变就不用重写它的索引。
pub fn stamps(c: &Connection) -> Result<HashMap<String, String>> {
    c.prepare_cached("SELECT id, stamp FROM node_index")?.query_map([], |r| Ok((r.get(0)?, r.get(1)?)))?.collect()
}

/// 每篇已索引笔记上次所在的文件（id -> 路径）：同一个 id 出现在几个文件里时，它就是正本（Core::rebuild）。
pub fn paths(c: &Connection) -> Result<HashMap<String, String>> {
    c.prepare_cached("SELECT id, path FROM node_index")?.query_map([], |r| Ok((r.get(0)?, r.get(1)?)))?.collect()
}

/// 双链会受标题变动影响的笔记：有待选链接指向 `titles` 里的标题，或有已解析的链接指向 `dst` 里的笔记。
pub fn linkers(c: &Connection, titles: &HashSet<String>, dst: &HashSet<Id>) -> Result<HashSet<Id>> {
    let mut out = HashSet::new();
    let mut by_title = c.prepare_cached("SELECT src FROM edge_index WHERE kind='pending' AND ty=?1")?;
    let mut by_dst = c.prepare_cached("SELECT src FROM edge_index WHERE kind='reference' AND dst=?1")?;
    for t in titles {
        out.extend(by_title.query_map([t], |r| r.get::<_, String>(0))?.filter_map(|r| r.ok()?.parse::<Id>().ok()));
    }
    for id in dst {
        out.extend(by_dst.query_map([id.to_string()], |r| r.get::<_, String>(0))?.filter_map(|r| r.ok()?.parse::<Id>().ok()));
    }
    Ok(out)
}

pub fn del(c: &Connection, id: Id) -> Result<()> {
    crate::excerpt_index::del(c, id)?;
    crate::attach_index::del(c, id)?;
    let id = id.to_string();
    // 先删 fts：它靠 node_index 的 rowid 找到自己那一行。
    c.prepare_cached("DELETE FROM fts WHERE rowid=(SELECT rowid FROM node_index WHERE id=?1)")?.execute([&id])?;
    c.prepare_cached("DELETE FROM node_index WHERE id=?1")?.execute([&id])?;
    c.prepare_cached("DELETE FROM edge_index WHERE src=?1")?.execute([&id])?;
    Ok(())
}

/// `links`：双链目标和解析出的笔记。`edge_index.dst` 都存 id；没解析出的记成 `pending`，目标标题放 `ty`。
/// `files`：知识库的 files/ 文件夹（附件文字的哈希要读文件）。返回这张卡新旧引用里有没有附件（有就要通知检索线程重看）。
pub fn put(c: &Connection, files: &Path, note: &Note, path: &str, stamp: &str, links: &[(String, Option<Id>)]) -> Result<bool> {
    let n = &note.node;
    let had = crate::attach_index::has(c, n.id)?;
    del(c, n.id)?;
    let id = n.id.to_string();
    let row = c.prepare_cached("INSERT INTO node_index VALUES(?1,?2,?3,?4,?5,?6)")?.insert(params![id, n.title, n.kind, n.status.word(), path, stamp])?;
    let mut edge = c.prepare_cached("INSERT INTO edge_index VALUES(?1,?2,?3,?4)")?;
    for (target, to) in links {
        match to {
            Some(to) => edge.execute(params![id, "reference", "", to.to_string()])?,
            None => edge.execute(params![id, "pending", target, ""])?,
        };
    }
    // 被拒绝的关系只留在文件里当记忆，不进索引。
    for r in note.relations.iter().filter(|r| r.live()) {
        let (kind, ty) = match &r.kind {
            RelationKind::Semantic(t) => ("semantic", t.as_str()),
            _ => ("contains", ""),
        };
        edge.execute(params![id, kind, ty, r.to.to_string()])?;
    }
    c.prepare_cached("INSERT INTO fts(rowid,id,title,body) VALUES(?1,?2,?3,?4)")?.execute(params![row, id, tokens(&n.title, false), tokens(&n.body, false)])?;
    crate::excerpt_index::put(c, note)?;
    Ok(crate::attach_index::put(c, files, note)? || had)
}

fn is_cjk(c: char) -> bool {
    matches!(c as u32, 0x3400..=0x9FFF | 0xF900..=0xFAFF | 0x20000..=0x2FFFF)
}

/// FTS5 自带分词不切中文：连续的汉字切成单字加相邻双字，各自当一个词，其余字符原样（交给 FTS5 切）。
/// 双字让"检索"不再匹配"检查索引"里隔开的两个字；单字让一个字的查询也能命中。
/// `query`：查询里的长串只留双字（单字已隐含在双字里，不留的话每个字都得命中、反而更宽）。
pub(crate) fn tokens(s: &str, query: bool) -> String {
    let mut out = String::with_capacity(s.len() * 3);
    let mut run: Vec<char> = Vec::new();
    let flush = |run: &mut Vec<char>, out: &mut String| {
        if !(query && run.len() > 1) {
            run.iter().for_each(|c| {
                out.push(*c);
                out.push(' ');
            });
        }
        run.windows(2).for_each(|w| {
            out.extend(w);
            out.push(' ');
        });
        run.clear();
    };
    for c in s.chars() {
        if is_cjk(c) {
            // 英文数字紧挨着汉字（"GPT4很好"）：先隔开，不然 FTS5 把"GPT4很"当成一个词，查"GPT4"找不到。
            if run.is_empty() && !out.is_empty() && !out.ends_with(' ') {
                out.push(' ');
            }
            run.push(c);
        } else {
            flush(&mut run, &mut out);
            out.push(c);
        }
    }
    flush(&mut run, &mut out);
    out
}

pub fn search(c: &Connection, query: &str, limit: usize) -> Result<Vec<Id>> {
    // 每个词各自加引号（里面的标点不会被当成 FTS5 语法），词之间是"且"。
    let words: Vec<String> = tokens(query, true).split_whitespace().map(|w| format!("\"{}\"", w.replace('"', "\"\""))).collect();
    if words.is_empty() {
        return Ok(Vec::new());
    }
    let expr = words.join(" ");
    let mut st = c.prepare_cached("SELECT id FROM fts WHERE fts MATCH ?1 ORDER BY rank LIMIT ?2")?;
    let ids = st.query_map(params![expr, limit as i64], |r| r.get::<_, String>(0))?;
    let body: Vec<Id> = ids.filter_map(|s| s.ok()?.parse().ok()).collect();
    // 正文和附件两个榜轮流取，谁也不把谁挤出名额；一张卡两边都中只算一次
    let files = crate::attach_index::search(c, query, limit)?;
    let (mut a, mut b) = (body.into_iter(), files.into_iter());
    let mut out: Vec<Id> = Vec::new();
    while out.len() < limit {
        let next = [a.next(), b.next()];
        if next.iter().all(Option::is_none) {
            break;
        }
        for id in next.into_iter().flatten() {
            if out.len() < limit && !out.contains(&id) {
                out.push(id);
            }
        }
    }
    Ok(out)
}
