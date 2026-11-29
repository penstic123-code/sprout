//! 摘录索引 excerpt_index（design/reading.md 第 3 节）：书上画标记时按书查"这本书摘过哪些位置"。
//! 派生表：从笔记的 `excerpt_at` 字段和 `excerpt_of` 关系解析（`index::put` / `index::del` 调用），随 node_index 一起重建。

use kb_domain::{excerpt, Excerpt, Id, Note, RelationKind};
use rusqlite::{params, Connection, Result};

pub fn del(c: &Connection, id: Id) -> Result<()> {
    c.prepare_cached("DELETE FROM excerpt_index WHERE node=?1")?.execute([id.to_string()])?;
    Ok(())
}

/// 不是摘录（没有出处字段，或没有指向书的关系）就什么也不写。
pub fn put(c: &Connection, note: &Note) -> Result<()> {
    let book = note.relations.iter().find(|r| r.live() && r.kind == RelationKind::Semantic(excerpt::RELATION.into())).map(|r| r.to);
    let (Some(book), Some(at)) = (book, Excerpt::of(&note.props)) else { return Ok(()) };
    let rects = serde_json::to_string(&at.rects).expect("矩形必能转 JSON");
    c.prepare_cached("INSERT INTO excerpt_index VALUES(?1,?2,?3,?4,?5)")?.execute(params![note.node.id.to_string(), book.to_string(), at.page, at.cfi, rects])?;
    Ok(())
}

/// 一本书上全部摘录的位置。`quote`、`at` 不在索引里，标记只需要位置。
pub fn of_book(c: &Connection, book: Id) -> Result<Vec<(Id, Excerpt)>> {
    let mut st = c.prepare_cached("SELECT node, page, cfi, rects FROM excerpt_index WHERE book=?1 ORDER BY page, node")?;
    let rows = st.query_map([book.to_string()], |r| {
        let rects: String = r.get(3)?;
        let at = Excerpt { page: r.get(1)?, cfi: r.get(2)?, turn: None, rects: serde_json::from_str(&rects).expect("表里只写合法的 JSON"), quote: String::new(), at: String::new(), color: None };
        Ok((r.get::<_, String>(0)?.parse().expect("表里只写合法的 id"), at))
    })?;
    rows.collect()
}
