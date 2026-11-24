//! 命令共用的小查找：按 id 或标题找节点，取出整篇笔记，往笔记里加关系、改关系状态。

use kb_domain::{body_version, Change, Id, Note, Relation, RelationKind, RelationStatus, Snapshot};
use serde_json::{json, Value};

use crate::command::{Cx, Plan};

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

/// 关系改指之后收拾一下：去掉自环和重复的边（同一条边留先出现的），包含排在最后（规范顺序）。
pub fn tidy(mut note: Note) -> Note {
    let mut kept: Vec<Relation> = Vec::new();
    for r in note.relations.drain(..) {
        if r.from != r.to && !kept.iter().any(|k| k.same_edge(r.from, r.to, &r.kind)) {
            kept.push(r);
        }
    }
    kept.sort_by_key(|r| r.kind == RelationKind::Contains);
    note.relations = kept;
    note
}

/// 改过包含关系的卡：它的任何一个孩子能走回它就是成环（包含是 DAG，data.md 3.2）。
pub fn makes_cycle(snap: &Snapshot, changes: &[Change], id: Id) -> bool {
    let mut work = snap.clone();
    changes.iter().for_each(|c| work.apply(c));
    work.relations.iter().filter(|r| r.from == id && r.kind == RelationKind::Contains).any(|r| crate::commands::reaches(&work, r.to, id))
}

pub fn with_relation(mut note: Note, r: Relation) -> Note {
    note.relations.push(r);
    note.relations.sort_by_key(|r| r.kind == RelationKind::Contains);
    note
}

/// 确认 / 拒绝一条建议（confirm_relation、reject_relation 共用）：参数 from、to、type，只改这条边的状态。
/// 拒绝时把来源里的正文版本记成此刻的，这样"正文变了才再提"按拒绝那一刻算。
pub fn restate(cx: &Cx, args: &Value, status: RelationStatus) -> Result<Plan, String> {
    let field = |k: &str| args[k].as_str().ok_or_else(|| format!("缺少 {k}"));
    let (from, to) = (node_id(cx.snap, field("from")?)?, node_id(cx.snap, field("to")?)?);
    let kind = RelationKind::Semantic(field("type")?.to_string());
    let before = note_of(cx.snap, from);
    let mut after = before.clone();
    let r = after.relations.iter_mut().find(|r| r.same_edge(from, to, &kind) && r.status == RelationStatus::Suggested).ok_or("没有这条建议关系")?;
    r.status = status;
    if let (RelationStatus::Rejected, Some(src)) = (status, r.source.as_mut()) {
        src.version = body_version(&before.node.body);
    }
    Ok(Plan::write(vec![Change::Note { before: Some(before), after: Some(after) }], json!({ "from": from, "to": to, "status": status.word() })))
}

/// 三个参数的 schema 共用。
pub fn edge_props() -> [(&'static str, Value); 3] {
    use crate::command::string;
    [("from", string("起点卡片 id 或标题")), ("to", string("终点卡片 id 或标题")), ("type", string("关系名"))]
}
