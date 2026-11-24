//! 命令共用的小查找：按 id 或标题找节点，取出整篇笔记，往笔记里加关系。

use kb_domain::{Id, Note, Relation, RelationKind, Snapshot};

/// 参数里的"某个节点"：可以写 id，也可以写标题（标题重名时要写 id）。
pub fn node_id(snap: &Snapshot, s: &str) -> Result<Id, String> {
    if let Some(id) = s.parse::<Id>().ok().filter(|id| snap.nodes.contains_key(id)) {
        return Ok(id);
    }
    let mut hits = snap.nodes.values().filter(|n| n.title == s);
    match (hits.next(), hits.next()) {
        (Some(n), None) => Ok(n.id),
        (None, _) => Err(format!("找不到节点：{s}")),
        _ => Err(format!("标题重名，请用 id：{s}")),
    }
}

/// 整篇笔记 = 节点 + 它 frontmatter 里的关系（语义在前，包含在后）。
pub fn note_of(snap: &Snapshot, id: Id) -> Note {
    let mine = snap.relations.iter().filter(|r| r.from == id);
    let semantic = mine.clone().filter(|r| matches!(r.kind, RelationKind::Semantic(_)));
    let contains = mine.filter(|r| r.kind == RelationKind::Contains);
    Note { node: snap.nodes[&id].clone(), relations: semantic.chain(contains).cloned().collect() }
}

pub fn with_relation(mut note: Note, r: Relation) -> Note {
    note.relations.push(r);
    note.relations.sort_by_key(|r| r.kind == RelationKind::Contains);
    note
}
