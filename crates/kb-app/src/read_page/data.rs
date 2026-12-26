//! 阅读页从快照里读的东西（design/reading.md 第 3、5 节）：库里有哪些书、一本书上的摘录标记、它的读书白板。
//! 都是纯函数，按快照现算：书 = 正文链接着 `files/` 里一份 PDF 或 EPUB 的卡（导入建的来源卡，inbox.md 5.3）；
//! 摘录 = 有 `excerpt_of` 关系指向书卡、属性里有 `excerpt_at` 的卡（高亮不另存）。

use kb_domain::{Excerpt, Id, RelationKind, Snapshot, excerpt, media, prop};

/// 书架上的一本书的阅读状态（来自 frontmatter `book_status` 或最近阅读记录）。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BookStatus {
    Unread,
    Reading,
    Finished,
    Archived,
}

/// 书架上的一本书。file：库内相对路径（`files/书.pdf` 或 `files/书.epub`）。
#[derive(Clone, Debug, PartialEq)]
pub struct Book {
    pub id: Id,
    pub title: String,
    pub file: String,
    pub status: BookStatus,
    pub category: Option<String>,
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

fn text_prop(props: &[(String, String)], key: &str) -> Option<String> {
    let raw = prop::get(props, key)?;
    let s = match prop::value(raw) {
        prop::Value::Text(s) | prop::Value::Number(s) | prop::Value::Date(s) => s,
        prop::Value::Bool(b) => b.to_string(),
        prop::Value::List(l) => l.into_iter().next().unwrap_or_default(),
    };
    let t = s.trim();
    (!t.is_empty()).then(|| t.to_string())
}

fn is_book_file(path: &str) -> bool {
    let lower = path.to_ascii_lowercase();
    lower.ends_with(".pdf") || lower.ends_with(".epub")
}

/// 库里的书，最近读过的在前（按 `reading` 表的先后）；没读过的按最近一张摘录或书卡新旧排。
pub fn books(snap: &Snapshot, recent: &[Id]) -> Vec<Book> {
    let rank = |id: Id| recent.iter().position(|&r| r == id).unwrap_or(usize::MAX);
    let mut out: Vec<(usize, Id, Book)> = snap
        .nodes
        .values()
        .filter(|n| !n.status.retired())
        .filter_map(|n| {
            let file = media::links(&n.body)
                .into_iter()
                .map(|(_, name)| format!("{}/{name}", media::FILES_DIR))
                .chain(media::attached(&n.body))
                .find(|f| is_book_file(f))?;
            let props = snap.props.get(&n.id).map(Vec::as_slice).unwrap_or(&[]);
            let fallback = if recent.contains(&n.id) { BookStatus::Reading } else { BookStatus::Unread };
            let status = match text_prop(props, "book_status").as_deref().map(str::to_ascii_lowercase).as_deref() {
                Some("finished") => BookStatus::Finished,
                Some("archived") => BookStatus::Archived,
                Some("reading") => BookStatus::Reading,
                Some("unread") => BookStatus::Unread,
                _ => fallback,
            };
            let category = text_prop(props, "book_category");
            Some(Book { id: n.id, title: n.title.clone(), file, status, category })
        })
        .map(|b| (rank(b.id), latest(snap, b.id).unwrap_or(b.id), b))
        .collect();
    out.sort_by(|a, b| a.0.cmp(&b.0).then_with(|| b.1.cmp(&a.1)));
    out.into_iter().map(|(_, _, b)| b).collect()
}

/// 非归档书里的全部非空分类（去重、排序，供书架顶栏筛选条使用）。
pub fn categories(books: &[Book]) -> Vec<String> {
    let mut cats: Vec<String> = books
        .iter()
        .filter(|b| b.status != BookStatus::Archived)
        .filter_map(|b| b.category.as_deref().map(str::trim).filter(|c| !c.is_empty()).map(str::to_string))
        .collect();
    cats.sort();
    cats.dedup();
    cats
}

/// 指向这本书的摘录卡 id（ULID，按时间递增；过滤已退役节点）。
fn excerpts(snap: &Snapshot, book: Id) -> impl Iterator<Item = Id> + '_ {
    let kind = RelationKind::Semantic(excerpt::RELATION.into());
    snap.relations
        .iter()
        .filter(move |r| r.live() && r.to == book && r.kind == kind && snap.nodes.get(&r.from).is_some_and(|n| !n.status.retired()))
        .map(|r| r.from)
}

/// 指向这本书的全部有效摘录卡 id（按 Id 升序，用于顶栏「按摘录出卡」）。
pub fn excerpt_ids(snap: &Snapshot, book: Id) -> Vec<Id> {
    let mut ids: Vec<Id> = excerpts(snap, book).collect();
    ids.sort();
    ids
}

fn latest(snap: &Snapshot, book: Id) -> Option<Id> {
    excerpts(snap, book).max()
}

fn quote_body(body: &str) -> Option<String> {
    let lines: Vec<&str> = body.lines().filter_map(|l| l.strip_prefix("> ").or_else(|| l.strip_prefix('>'))).collect();
    let joined = lines.join("\n");
    let t = joined.trim();
    (!t.is_empty()).then(|| t.to_string())
}

/// 这本书上要画的标记（支持 PDF 页码与 EPUB CFI / 摘录正文解算）。
pub fn marks_with(snap: &Snapshot, book: Id, epub: Option<&super::epub_lay::EpubLayout>) -> Vec<Mark> {
    excerpts(snap, book)
        .filter_map(|node| {
            let at = Excerpt::of(snap.props.get(&node)?)?;
            let body = &snap.nodes[&node].body;
            let framed = media::first(body).is_some();
            let (page, rects) = if let Some(lay) = epub.filter(|_| at.cfi.is_some() || at.page.is_none()) {
                let needle = quote_body(body);
                let quote = (!at.quote.is_empty()).then_some(at.quote.as_str());
                lay.resolve_mark(at.cfi.as_deref(), needle.as_deref(), quote, at.page, &at.rects)?
            } else {
                (at.page?.checked_sub(1)?, at.rects)
            };
            Some(Mark { node, page, rects, framed, color: at.color })
        })
        .collect()
}

/// 这本书上要画的标记（仅 PDF 页码摘录的简化入口）。
#[allow(dead_code)]
pub fn marks(snap: &Snapshot, book: Id) -> Vec<Mark> {
    marks_with(snap, book, None)
}

/// 摘录卡出处解算结果：已定位到 `(书, 0 起始页码, 矩形)`，或 EPUB 尚未分页待开书后解析。
pub enum SourceHit {
    Resolved(Id, u32, Vec<[f32; 4]>),
    PendingEpub(Id),
}

/// 一张摘录卡的出处（支持 PDF 与 EPUB CFI 回跳）；不是摘录返回 None。
pub fn source_with<'a>(snap: &Snapshot, node: Id, epub_of: impl FnOnce(Id) -> Option<&'a super::epub_lay::EpubLayout>) -> Option<SourceHit> {
    let kind = RelationKind::Semantic(excerpt::RELATION.into());
    let book = snap.relations.iter().find(|r| r.live() && r.from == node && r.kind == kind)?.to;
    let at = Excerpt::of(snap.props.get(&node)?)?;
    if at.turn.is_some() {
        return None;
    }
    if at.cfi.is_some() || at.page.is_none() {
        let Some(lay) = epub_of(book) else {
            return Some(SourceHit::PendingEpub(book));
        };
        let needle = snap.nodes.get(&node).and_then(|n| quote_body(&n.body));
        let quote = (!at.quote.is_empty()).then_some(at.quote.as_str());
        let (page, rects) = lay.resolve_mark(at.cfi.as_deref(), needle.as_deref(), quote, at.page, &at.rects).unwrap_or((0, Vec::new()));
        return Some(SourceHit::Resolved(book, page, rects));
    }
    Some(SourceHit::Resolved(book, at.page?.checked_sub(1)?, at.rects))
}

/// 一张摘录卡的出处：书卡、页（从 0 数）、矩形（回跳用）。不是摘录是 None。
#[allow(dead_code)]
pub fn source(snap: &Snapshot, node: Id) -> Option<(Id, u32, Vec<[f32; 4]>)> {
    match source_with(snap, node, |_| None)? {
        SourceHit::Resolved(book, page, rects) => Some((book, page, rects)),
        SourceHit::PendingEpub(_) => None,
    }
}

#[cfg(test)]
mod tests {
    use kb_domain::{Node, Relation, Status};

    use super::*;

    fn book_node(id: u128, title: &str) -> (Id, Node) {
        (Id(id), Node { id: Id(id), kind: "note".into(), status: Status::Confirmed, title: title.into(), body: format!("[{title}](../files/b{id}.pdf)\n"), aliases: vec![] })
    }

    fn excerpt_rel(snap: &mut Snapshot, excerpt_id: u128, book: Id) {
        snap.nodes.insert(Id(excerpt_id), Node { id: Id(excerpt_id), kind: "note".into(), status: Status::Draft, title: String::new(), body: "> 摘录\n".into(), aliases: vec![] });
        snap.relations.push(Relation::new(Id(excerpt_id), book, RelationKind::Semantic(excerpt::RELATION.into())));
    }

    #[test]
    fn unread_books_fall_back_to_latest_excerpt_or_book_id() {
        let mut snap = Snapshot::default();
        for (id, node) in [book_node(1, "甲"), book_node(2, "乙"), book_node(3, "丙")] {
            snap.nodes.insert(id, node);
        }
        // 甲（id=1）有一张更新的摘录（id=10），排在无摘录但书卡更新的丙（id=3）、乙（id=2）前面。
        excerpt_rel(&mut snap, 10, Id(1));
        let ids: Vec<Id> = books(&snap, &[]).into_iter().map(|b| b.id).collect();
        assert_eq!(ids, vec![Id(1), Id(3), Id(2)]);
    }

    #[test]
    fn recent_reads_precede_unread_books_in_exact_reading_order() {
        let mut snap = Snapshot::default();
        for (id, node) in [book_node(1, "甲"), book_node(2, "乙"), book_node(3, "丙"), book_node(4, "丁")] {
            snap.nodes.insert(id, node);
        }
        // 未读的丁（id=4）带最新摘录（id=99），仍排在所有已读书之后；已读书严格按 recent 顺序排。
        excerpt_rel(&mut snap, 99, Id(4));
        excerpt_rel(&mut snap, 50, Id(1));
        let ids: Vec<Id> = books(&snap, &[Id(2), Id(1)]).into_iter().map(|b| b.id).collect();
        assert_eq!(ids, vec![Id(2), Id(1), Id(4), Id(3)]);
    }

    #[test]
    fn recognizes_epub_and_parses_book_status_and_category() {
        let mut snap = Snapshot::default();
        snap.nodes.insert(
            Id(1),
            Node { id: Id(1), kind: "note".into(), status: Status::Confirmed, title: "EPUB 书".into(), body: "[EPUB 书](../files/novel.EPUB)\n".into(), aliases: vec![] },
        );
        snap.nodes.insert(
            Id(2),
            Node { id: Id(2), kind: "note".into(), status: Status::Confirmed, title: "已读完".into(), body: "[已读完](../files/done.pdf)\n".into(), aliases: vec![] },
        );
        snap.nodes.insert(
            Id(3),
            Node { id: Id(3), kind: "note".into(), status: Status::Confirmed, title: "归档书".into(), body: "[归档书](../files/old.epub)\n".into(), aliases: vec![] },
        );
        snap.nodes.insert(
            Id(4),
            Node { id: Id(4), kind: "note".into(), status: Status::Confirmed, title: "未读覆盖".into(), body: "[未读覆盖](../files/u.pdf)\n".into(), aliases: vec![] },
        );
        snap.props.insert(Id(1), vec![("book_category".into(), "  \"文学\" ".into())]);
        snap.props.insert(Id(2), vec![("book_status".into(), " finished ".into()), ("book_category".into(), "经济".into())]);
        snap.props.insert(Id(3), vec![("book_status".into(), "archived".into()), ("book_category".into(), "隐藏分类".into())]);
        snap.props.insert(Id(4), vec![("book_status".into(), "unread".into()), ("book_category".into(), "   ".into())]);

        // Id(1) 没写 book_status，在 recent 里所以回落为 Reading；Id(4) 虽在 recent 里但显式标为 unread。
        let got = books(&snap, &[Id(1), Id(4)]);
        let by_id = |id: Id| got.iter().find(|b| b.id == id).unwrap();

        assert_eq!(by_id(Id(1)).file, "files/novel.EPUB");
        assert_eq!(by_id(Id(1)).status, BookStatus::Reading);
        assert_eq!(by_id(Id(1)).category.as_deref(), Some("文学"));

        assert_eq!(by_id(Id(2)).status, BookStatus::Finished);
        assert_eq!(by_id(Id(2)).category.as_deref(), Some("经济"));

        assert_eq!(by_id(Id(3)).file, "files/old.epub");
        assert_eq!(by_id(Id(3)).status, BookStatus::Archived);

        assert_eq!(by_id(Id(4)).status, BookStatus::Unread);
        assert_eq!(by_id(Id(4)).category, None);

        // categories 排除归档书和空分类。
        assert_eq!(categories(&got), vec!["文学".to_string(), "经济".to_string()]);
    }
}
