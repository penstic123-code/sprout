//! 阅读页从快照里读的东西（design/reading.md 第 3、5 节）：库里有哪些书、一本书上的摘录标记、它的读书白板。
//! 都是纯函数，按快照现算：书 = 正文链接着 `files/` 里一份 PDF 的卡（导入建的来源卡，inbox.md 5.3）；
//! 摘录 = 有 `excerpt_of` 关系指向书卡、属性里有 `excerpt_at` 的卡（高亮不另存）。

use kb_domain::{Excerpt, Id, RelationKind, Snapshot, excerpt, media};

/// 书架上的一本书。file：库内相对路径（`files/书.pdf`）。
#[derive(Clone, Debug, PartialEq)]
pub struct Book {
    pub id: Id,
    pub title: String,
    pub file: String,
}

/// 书上的一处标记：哪张摘录、第几页（从 0 数，文档线程的页码）、页面坐标的矩形；framed = 框的区域，否则文字摘录；color = MarginNote 标注色名。
#[derive(Clone, Debug, PartialEq)]
pub struct Mark {
    pub node: Id,
    pub page: u32,
    pub rects: Vec<[f32; 4]>,
    pub framed: bool,
    pub color: Option<String>,
}

/// 库里的书，最近摘过的在前（还没有"读到哪"的时间时用最后一张摘录的时间；没摘过的按书卡新旧）。
pub fn books(snap: &Snapshot) -> Vec<Book> {
    let mut out: Vec<(Id, Book)> = snap
        .nodes
        .values()
        .filter(|n| !n.status.retired())
        .filter_map(|n| {
            let file = media::attached(&n.body).into_iter().find(|f| f.to_ascii_lowercase().ends_with(".pdf"))?;
            Some(Book { id: n.id, title: n.title.clone(), file })
        })
        .map(|b| (latest(snap, b.id).unwrap_or(b.id), b))
        .collect();
    out.sort_by(|a, b| b.0.cmp(&a.0));
    out.into_iter().map(|(_, b)| b).collect()
}

/// 指向这本书的摘录卡 id（ULID，按时间递增）。
fn excerpts(snap: &Snapshot, book: Id) -> impl Iterator<Item = Id> + '_ {
    let kind = RelationKind::Semantic(excerpt::RELATION.into());
    snap.relations.iter().filter(move |r| r.live() && r.to == book && r.kind == kind && snap.nodes.contains_key(&r.from)).map(|r| r.from)
}

fn latest(snap: &Snapshot, book: Id) -> Option<Id> {
    excerpts(snap, book).max()
}

/// 这本书上要画的标记（只 PDF 的：有页码的摘录）。
pub fn marks(snap: &Snapshot, book: Id) -> Vec<Mark> {
    excerpts(snap, book)
        .filter_map(|node| {
            let at = Excerpt::of(snap.props.get(&node)?)?;
            let framed = media::first(&snap.nodes[&node].body).is_some();
            Some(Mark { node, page: at.page?.checked_sub(1)?, rects: at.rects, framed, color: at.color })
        })
        .collect()
}

/// 一张摘录卡的出处：书卡、页（从 0 数）、矩形（回跳用）。不是摘录是 None。
pub fn source(snap: &Snapshot, node: Id) -> Option<(Id, u32, Vec<[f32; 4]>)> {
    let kind = RelationKind::Semantic(excerpt::RELATION.into());
    let book = snap.relations.iter().find(|r| r.live() && r.from == node && r.kind == kind)?.to;
    let at = Excerpt::of(snap.props.get(&node)?)?;
    Some((book, at.page?.checked_sub(1)?, at.rects))
}
