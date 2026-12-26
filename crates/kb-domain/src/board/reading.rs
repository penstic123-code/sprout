//! 阅读分屏、摘录和收集盒共用的书与白板对应关系。旧库只读推断，不迁移或重排卡片。

use std::collections::HashMap;

use super::{KIND, MAP, Space, whole};
use crate::{Id, Instance, RelationKind, Snapshot, excerpt, prop, shelf};

/// 记在读书白板的枢纽卡上，书名和白板名都能改。
pub const READING_BOOK: &str = "reading_book";

fn owner(snap: &Snapshot, frame: &Instance) -> Option<Id> {
    let raw = prop::get(snap.props.get(&frame.node)?, READING_BOOK)?;
    let node = snap.nodes.get(&frame.node)?;
    if !matches!(node.kind.as_str(), KIND | MAP) || node.status.retired() { return None; }
    raw.trim().parse().ok()
}

/// 框实例或旧区域 → 书卡。没有明确归属的旧板，只在所有摘录来自同一本书时认领。
pub fn book_boards(snap: &Snapshot) -> HashMap<Id, Id> {
    let excerpts: HashMap<Id, Id> = snap.relations.iter()
        .filter(|r| r.live() && matches!(&r.kind, RelationKind::Semantic(k) if k == excerpt::RELATION))
        .map(|r| (r.from, r.to)).collect();
    let mut inferred: HashMap<Id, Option<Id>> = HashMap::new();
    for i in &snap.instances {
        let Some(&book) = excerpts.get(&i.node) else { continue };
        let board = if i.region == shelf::ID {
            let root = std::iter::successors(Some(i), |x| x.parent.and_then(|p| snap.instance(p))).last().unwrap();
            if root.id == i.id || !snap.nodes.get(&root.node).is_some_and(|n| n.kind == KIND) { continue; }
            root.id
        } else {
            i.region
        };
        let source = inferred.entry(board).or_insert(Some(book));
        if *source != Some(book) { *source = None; }
    }
    for f in &snap.instances {
        if let Some(book) = owner(snap, f) { inferred.insert(f.id, Some(book)); }
    }
    inferred.into_iter().filter_map(|(board, source)| {
        let book = source?;
        snap.nodes.get(&book).filter(|n| !n.status.retired()).map(|_| (board, book))
    }).collect()
}

/// 新板按书卡 id 识别，即使改过名、挪到地图或已清空摘录。旧板不能只凭书名匹配。
pub fn reading_space(snap: &Snapshot, book: Id, title: &str) -> Option<Space> {
    let frame = |f: &Instance| Space::Frame { region: f.region, frame: f.id };
    if let Some(f) = snap.instances.iter().find(|f| owner(snap, f) == Some(book)) {
        return Some(frame(f));
    }
    let boards = book_boards(snap);
    snap.instances.iter()
        .filter(|f| whole(f) && boards.get(&f.id) == Some(&book))
        .min_by_key(|f| (snap.nodes[&f.node].title != title, f.id))
        .map(frame)
        .or_else(|| snap.regions.values()
            .filter(|r| r.page.is_none() && r.id != shelf::ID && r.name == title && boards.get(&r.id) == Some(&book))
            .min_by_key(|r| r.id).map(|r| Space::Root(r.id)))
}

pub fn book_frame(snap: &Snapshot, book: Id) -> Option<Id> {
    reading_space(snap, book, &snap.nodes.get(&book)?.title)?.parent()
}
