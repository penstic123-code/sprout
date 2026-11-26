//! 附件文字进检索（design/inbox.md 5.6）：卡引用的 `files/` 文件 → 内容哈希 → `extract` 表的文字 → `fts_file`（一页一行）。
//! 派生表：`attach_index`（卡引用了哪些文件）、`fts_file`（全文）、`file_hash`（文件内容哈希的缓存，按大小和修改时间判断），
//! 随 node_index 一起重建；文字本身在权威表 `extract`，所以重建不用重新取字。
//! 两个时刻会写：卡被索引时（`put`），和一份文件取完字时（`fill`，Core::put_extract 对引用它的卡调）。

use std::{fs, path::Path, time::UNIX_EPOCH};

use kb_domain::{extract::Attachment, fnv64_bytes, media, Id, Note};
use rusqlite::{params, Connection, OptionalExtension, Result};

use crate::index::tokens;

/// 这张卡现在有没有附件索引（`index::put` 在清掉旧的之前问，用来判断"新旧引用里有没有附件"）。
pub fn has(c: &Connection, id: Id) -> Result<bool> {
    c.prepare_cached("SELECT EXISTS(SELECT 1 FROM attach_index WHERE node=?1)")?.query_row([id.to_string()], |r| r.get(0))
}

/// 删这张卡的附件索引。fts_file 的 id 列有索引（不是 UNINDEXED），按它匹配删，不用扫全表。
pub fn del(c: &Connection, id: Id) -> Result<()> {
    c.prepare_cached("DELETE FROM fts_file WHERE fts_file MATCH ?1")?.execute([format!("id : \"{id}\"")])?;
    c.prepare_cached("DELETE FROM attach_index WHERE node=?1")?.execute([id.to_string()])?;
    Ok(())
}

/// 记下这张卡引用的附件并写它们的全文（调用方先 `del`）。返回有没有附件。
pub fn put(c: &Connection, files: &Path, note: &Note) -> Result<bool> {
    let id = note.node.id;
    let mut ins = c.prepare_cached("INSERT INTO attach_index VALUES(?1,?2)")?;
    let mut any = false;
    for file in media::attached(&note.node.body) {
        // 文件不在（链接写错、还没放进来）就不记：它出现后卡下次被索引时再记
        if hash(c, files, &file)?.is_some() {
            ins.execute(params![id.to_string(), file])?;
            any = true;
        }
    }
    fill(c, id)?;
    Ok(any)
}

/// 文件内容哈希（`extract` 表的键）；缓存按大小和修改时间，没变就不重读。
fn hash(c: &Connection, files: &Path, file: &str) -> Result<Option<u64>> {
    let path = files.parent().expect("files 在知识库文件夹里").join(file);
    let Ok(meta) = fs::metadata(&path) else { return Ok(None) };
    let stamp = meta.modified().ok().and_then(|t| t.duration_since(UNIX_EPOCH).ok()).map_or(0, |d| d.as_nanos() as i64);
    let size = meta.len() as i64;
    let cached: Option<(i64, i64, i64)> = c.prepare_cached("SELECT size, mtime, hash FROM file_hash WHERE name=?1")?.query_row([file], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?))).optional()?;
    if let Some((s, m, h)) = cached
        && (s, m) == (size, stamp)
    {
        return Ok(Some(h as u64));
    }
    let Ok(bytes) = fs::read(&path) else { return Ok(None) };
    let h = fnv64_bytes(&bytes);
    c.prepare_cached("INSERT OR REPLACE INTO file_hash VALUES(?1,?2,?3,?4)")?.execute(params![file, size, stamp, h as i64])?;
    Ok(Some(h))
}

/// 这张卡的 fts_file 按 extract 里现有的文字重写（先删后写）。
pub fn fill(c: &Connection, id: Id) -> Result<()> {
    c.prepare_cached("DELETE FROM fts_file WHERE fts_file MATCH ?1")?.execute([format!("id : \"{id}\"")])?;
    let mut ins = c.prepare_cached("INSERT INTO fts_file(id,file,page,text) VALUES(?1,?2,?3,?4)")?;
    for a in attachments(c, Some(id))? {
        for (page, text) in a.pages.iter().enumerate().filter(|(_, t)| !t.trim().is_empty()) {
            ins.execute(params![id.to_string(), a.file, page as i64, tokens(text, false)])?;
        }
    }
    Ok(())
}

/// 引用了这份内容的卡：一份文件取完字后要重写的那些。
pub fn nodes_of(c: &Connection, hash: u64) -> Result<Vec<Id>> {
    let mut q = c.prepare_cached("SELECT DISTINCT a.node FROM attach_index a JOIN file_hash f ON f.name=a.file WHERE f.hash=?1")?;
    let ids = q.query_map([hash as i64], |r| r.get::<_, String>(0))?;
    Ok(ids.filter_map(|s| s.ok()?.parse().ok()).collect())
}

/// 卡引用的、已取过字的附件和各页文字；`node` 为 None = 全库。
pub fn attachments(c: &Connection, node: Option<Id>) -> Result<Vec<Attachment>> {
    let mut q = c.prepare_cached(
        "SELECT a.node, a.file, e.text FROM attach_index a JOIN file_hash f ON f.name=a.file JOIN extract e ON e.hash=f.hash \
         WHERE ?1 IS NULL OR a.node=?1 ORDER BY a.node, a.file, e.page",
    )?;
    let rows = q.query_map([node.map(|n| n.to_string())], |r| Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?, r.get::<_, String>(2)?)))?;
    let mut out: Vec<Attachment> = Vec::new();
    for row in rows {
        let (n, file, text) = row?;
        let Ok(n) = n.parse::<Id>() else { continue };
        match out.last_mut() {
            Some(a) if a.node == n && a.file == file => a.pages.push(text),
            _ => out.push(Attachment { node: n, file, pages: vec![text] }),
        }
    }
    Ok(out)
}

/// FTS5 的查询式：每个词各自加引号，只在 text 列里找（id 列也有索引，不能让问句匹配到它）。
fn expr(query: &str) -> Option<String> {
    let words: Vec<String> = tokens(query, true).split_whitespace().map(|w| format!("\"{}\"", w.replace('"', "\"\""))).collect();
    (!words.is_empty()).then(|| format!("text : ({})", words.join(" ")))
}

/// 附件文字里命中的卡，按相关度（一张卡取它最好的一页）。
pub fn search(c: &Connection, query: &str, limit: usize) -> Result<Vec<Id>> {
    let Some(expr) = expr(query) else { return Ok(Vec::new()) };
    let mut q = c.prepare_cached("SELECT id FROM fts_file WHERE fts_file MATCH ?1 GROUP BY id ORDER BY min(rank) LIMIT ?2")?;
    let ids = q.query_map(params![expr, limit as i64], |r| r.get::<_, String>(0))?;
    Ok(ids.filter_map(|s| s.ok()?.parse().ok()).collect())
}

/// 这张卡命中最好的一页：(页, 这页里含问句原文的那一行，没有就是页首一行)。
pub fn hit(c: &Connection, node: Id, query: &str) -> Result<Option<(u32, String)>> {
    let Some(expr) = expr(query) else { return Ok(None) };
    let found: Option<(String, i64)> = c
        .prepare_cached("SELECT file, page FROM fts_file WHERE fts_file MATCH ?1 AND id=?2 ORDER BY rank LIMIT 1")?
        .query_row(params![expr, node.to_string()], |r| Ok((r.get(0)?, r.get(1)?)))
        .optional()?;
    let Some((file, page)) = found else { return Ok(None) };
    let text: String = c
        .prepare_cached("SELECT e.text FROM file_hash f JOIN extract e ON e.hash=f.hash WHERE f.name=?1 AND e.page=?2")?
        .query_row(params![file, page], |r| r.get(0))?;
    let line = text.lines().find(|l| l.contains(query)).or_else(|| text.lines().next()).unwrap_or_default();
    Ok(Some((page as u32, line.to_string())))
}
