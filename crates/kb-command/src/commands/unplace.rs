//! 命令 unplace：把白板上的卡片或子白板收回收集盒（笔记和正文都留着；一次操作、一次撤销）。
//! - 单张卡：只删白板实例。这张笔记在白板上一个实例都不剩时，同时删掉两头有它的包含关系（出了白板就不属于任何框；
//!   不删的话再摆上白板时会被拉回旧框）。
//! - 子白板（框）：不删，原样搬到收集盒的架子上（kb-domain `shelf.rs`）——框连同一层层往里的子实例、组件、笔迹一起换区域，
//!   父级和局部坐标都不变。为什么：收回再摆回必须内容一样、什么都不丢；摆回就是把同一个框 `move` 回白板（design/inbox.md 第 4 节）。
//!   框离开原来的父框由 `nest::follow` 第 1 条照"拖出到根空间"改包含关系，框里的包含关系不动。

use std::collections::{BTreeSet, HashSet};

use kb_domain::{shelf, Change, Id, Instance, RelationKind, Stroke};
use serde::Deserialize;
use serde_json::{json, Value};

use crate::{command::*, notes::note_of};

pub struct Unplace;

#[derive(Deserialize)]
struct Args {
    #[serde(default)]
    instances: Vec<Id>,
}

impl Command for Unplace {
    fn name(&self) -> &'static str {
        "unplace"
    }

    fn schema(&self) -> Value {
        obj("把白板上的卡片或子白板收进收集盒（卡只删白板实例、保留笔记；子白板连同里面的东西原样收起，摆回来什么都不丢；可撤销）。", &[("instances", ids("要收回收集盒的实例 id"))], &["instances"])
    }

    fn plan(&self, cx: &Cx, args: Value) -> Result<Plan, String> {
        let a: Args = parse_args(args)?;
        let snap = cx.snap;
        let asked: HashSet<Id> = a.instances.iter().copied().filter(|&i| snap.instance(i).is_some_and(|i| !shelf::holds(i))).collect();
        // 祖先也在这次要收的里面的不单独处理：跟着祖先走。
        let mut picked: Vec<&Instance> = snap.instances.iter().filter(|i| asked.contains(&i.id) && !kb_layout::space::ancestors(snap, i.id).skip(1).any(|x| asked.contains(&x.id))).collect();
        picked.sort_by_key(|i| i.id);
        if picked.is_empty() {
            return Err("没有要收回收集盒的卡片".into());
        }
        let parents: HashSet<Id> = snap.instances.iter().filter_map(|i| i.parent).collect();
        let is_board = |i: &Instance| parents.contains(&i.id) || snap.nodes.get(&i.node).is_some_and(kb_domain::board::is_board);
        let mut changes = Vec::new();
        if picked.iter().any(|i| is_board(i)) && !snap.regions.contains_key(&shelf::ID) {
            changes.push(Change::Region { before: None, after: Some(shelf::region()) });
        }
        // off：离开白板的实例（删掉的卡、搬上架子的整棵子树），外面圈着它们的 fit 笔迹要去掉这些成员。
        let (mut off, mut deleted) = (HashSet::new(), Vec::new());
        for i in picked {
            if is_board(i) {
                let moved = super::move_::relocate(snap, i, Instance { region: shelf::ID, parent: None, ..i.clone() });
                for c in &moved {
                    match c {
                        Change::Instance { after: Some(x), .. } => _ = off.insert(x.id),
                        Change::Stroke { after: Some(t), .. } => _ = off.insert(t.id),
                        _ => {}
                    }
                }
                changes.extend(moved);
            } else {
                off.insert(i.id);
                deleted.push(i);
                changes.push(Change::Instance { before: Some(i.clone()), after: None });
            }
        }
        // 框外圈着离开白板的实例的 fit 笔迹：去掉这些成员（跟着子树上架子的笔迹不算，off 里有它们的 id）。
        let mut fits: Vec<&Stroke> = snap.strokes.values().filter(|s| !off.contains(&s.id) && s.members.iter().any(|m| off.contains(m))).collect();
        fits.sort_by_key(|s| s.id);
        for s in fits {
            let members: Vec<Id> = s.members.iter().copied().filter(|m| !off.contains(m)).collect();
            changes.push(Change::Stroke { before: Some(s.clone()), after: (!members.is_empty()).then(|| Stroke { members, ..s.clone() }) });
        }
        // 单张卡删完后白板上一个实例都不剩的笔记：两头有它的包含关系都删。
        let gone: HashSet<Id> = deleted.iter().map(|i| i.id).collect();
        let unplaced: BTreeSet<Id> = deleted.iter().map(|i| i.node).filter(|&n| snap.instances.iter().all(|i| i.node != n || gone.contains(&i.id))).collect();
        let holds = |r: &kb_domain::Relation| r.kind == RelationKind::Contains && (unplaced.contains(&r.to) || unplaced.contains(&r.from));
        let owners: BTreeSet<Id> = snap.relations.iter().filter(|r| holds(r)).map(|r| r.from).collect();
        for owner in owners {
            let before = note_of(snap, owner);
            let mut after = before.clone();
            after.relations.retain(|r| !holds(r));
            if after.relations.len() != before.relations.len() {
                changes.push(Change::Note { before: Some(before), after: Some(after) });
            }
        }
        Ok(Plan::write(changes, json!({ "unplaced": a.instances })))
    }
}
