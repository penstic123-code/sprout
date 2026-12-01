//! 命令共用的小查找：按 id 或标题找节点，取出整篇笔记，往笔记里加关系、改关系状态。

use std::collections::{BTreeSet, HashMap};

use kb_domain::{body_version, Change, Id, Note, Relation, RelationKind, RelationStatus, Snapshot, Stroke};
use serde_json::{json, Value};

use crate::command::{Cx, Plan};

/// 参数里的"某个节点"：可以写 id，也可以写标题（标题重名时要写 id）。
pub fn node_id(snap: &Snapshot, s: &str) -> Result<Id, String> {
    if let Some(id) = s.parse::<Id>().ok().filter(|id| snap.nodes.contains_key(id)) {
        return Ok(id);
    }
    // 空标题不是名字（新卡可以没标题）：空串不按标题认。
    let mut hits = snap.nodes.values().filter(|n| !s.trim().is_empty() && n.title == s);
    match (hits.next(), hits.next()) {
        (Some(n), None) => Ok(n.id),
        (None, _) => Err(format!("找不到节点：{s}")),
        _ => Err(format!("标题重名，请用 id：{s}")),
    }
}

/// 整篇笔记（规则在 `Snapshot::note`）；调用方已确认 id 存在。
pub fn note_of(snap: &Snapshot, id: Id) -> Note {
    snap.note(id).expect("调用方已确认节点存在")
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
/// 边 = 快照的边里去掉本次改过的笔记、再加上这些笔记改后的边（和 `Snapshot::apply` 对笔记关系的处理一致），不克隆快照。
pub fn makes_cycle(snap: &Snapshot, changes: &[Change], id: Id) -> bool {
    let edited: HashMap<Id, &[Relation]> = changes
        .iter()
        .filter_map(|c| match c {
            Change::Note { before, after } => Some((before.as_ref().or(after.as_ref())?.node.id, after.as_ref().map_or(&[][..], |n| &n.relations[..]))),
            _ => None,
        })
        .collect();
    let edges = || snap.relations.iter().filter(|r| !edited.contains_key(&r.from)).chain(edited.values().flat_map(|rs| rs.iter()));
    edges().filter(|r| r.from == id && r.kind == RelationKind::Contains).any(|r| crate::commands::reaches_over(edges(), r.to, id))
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
    use crate::command::{id, string};
    [("from", id("起点卡片 id 或标题")), ("to", id("终点卡片 id 或标题")), ("type", string("关系名"))]
}

/// 删掉这些笔记要的全部改动（delete、deck_delete、reject_card 共用，命令层只有这一条删除规则）：
/// 笔记和它的全部实例、编辑页上的笔迹、别的笔记里指向它的关系、两头有它的弯法、跟着它的 fit 笔迹
/// （成员全被删的笔迹一起删，只删了一部分的把成员去掉）。被删实例里的子实例、笔迹、组件不在这里改：
/// 交给 `nest::follow` 第 4 条挂到上一层并换算坐标。
pub fn remove(snap: &Snapshot, nodes: &BTreeSet<Id>) -> Vec<Change> {
    let mut changes: Vec<Change> = Vec::new();
    let dead: BTreeSet<Id> = snap.instances.iter().filter(|i| nodes.contains(&i.node)).map(|i| i.id).collect();
    for &n in nodes {
        changes.push(Change::Note { before: Some(note_of(snap, n)), after: None });
    }
    changes.extend(snap.instances.iter().filter(|i| dead.contains(&i.id)).map(|i| Change::Instance { before: Some(i.clone()), after: None }));
    // 编辑页上画的笔迹跟着笔记走（撤销删除时一起回来）。
    changes.extend(snap.strokes.values().filter(|s| s.page.as_ref().is_some_and(|p| nodes.contains(&p.note))).map(|s| Change::Stroke { before: Some(s.clone()), after: None }));
    for s in snap.strokes.values().filter(|s| s.members.iter().any(|m| dead.contains(m))) {
        let members: Vec<Id> = s.members.iter().copied().filter(|m| !dead.contains(m)).collect();
        let after = (!members.is_empty()).then(|| Stroke { members, ..s.clone() });
        changes.push(Change::Stroke { before: Some(s.clone()), after });
    }
    changes.extend(snap.bends.values().filter(|b| nodes.contains(&b.from) || nodes.contains(&b.to)).map(|b| Change::Bend { before: Some(b.clone()), after: None }));
    // 别的笔记里指向被删卡的线：从那些笔记里拿掉。
    let sources: BTreeSet<Id> = snap.relations.iter().filter(|r| nodes.contains(&r.to) && !nodes.contains(&r.from)).map(|r| r.from).collect();
    for s in sources {
        let before = note_of(snap, s);
        let mut after = before.clone();
        after.relations.retain(|r| !nodes.contains(&r.to));
        changes.push(Change::Note { before: Some(before), after: Some(after) });
    }
    changes
}
