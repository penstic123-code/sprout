//! 命令 unplace：把白板上的卡片或子白板实例撤回收集盒（只删实例、保留笔记和正文；可撤销）。
//! 撤回子白板时连同其内部后代子卡/子框/组件/笔迹原子撤回，不把内部卡片炸散到父空间；
//! 若某张笔记在所有白板上的实例都已撤回，同时清理指向它与从它出发的包含关系，避免再次摆上白板时留脏边或被拉回旧框。

use std::collections::{BTreeSet, HashMap, HashSet, VecDeque};

use kb_domain::{Change, Id, RelationKind, Stroke};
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
        obj("把白板上的实例（含子白板及其后代）收进收集盒（只删白板实例，保留笔记本身，可撤销）。", &[("instances", ids("要收回收集盒的实例 id"))], &["instances"])
    }

    fn plan(&self, cx: &Cx, args: Value) -> Result<Plan, String> {
        let a: Args = parse_args(args)?;
        let mut kids_of: HashMap<Id, Vec<Id>> = HashMap::new();
        for inst in &cx.snap.instances {
            if let Some(p) = inst.parent {
                kids_of.entry(p).or_default().push(inst.id);
            }
        }
        for list in kids_of.values_mut() {
            list.sort();
        }
        let mut removed_ids = HashSet::new();
        let mut ordered_removed = Vec::new();
        let mut queue = VecDeque::new();
        for &id in &a.instances {
            if cx.snap.instance(id).is_some() && removed_ids.insert(id) {
                queue.push_back(id);
            }
        }
        while let Some(id) = queue.pop_front() {
            ordered_removed.push(id);
            if let Some(kids) = kids_of.get(&id) {
                for &k in kids {
                    if removed_ids.insert(k) {
                        queue.push_back(k);
                    }
                }
            }
        }
        if ordered_removed.is_empty() {
            return Err("没有要收回收集盒的卡片".into());
        }
        let mut changes = Vec::new();
        let mut touched_nodes = BTreeSet::new();
        for &id in &ordered_removed {
            let Some(inst) = cx.snap.instance(id) else { continue };
            touched_nodes.insert(inst.node);
            changes.push(Change::Instance { before: Some(inst.clone()), after: None });
        }
        // 子白板内部的组件与笔迹随整框原子撤回（Undo 时一并恢复）；外部绑定到被撤回实例的 fit 笔迹同步去掉失效成员。
        let mut comps: Vec<Id> = cx.snap.components.values().filter(|c| c.parent.is_some_and(|p| removed_ids.contains(&p))).map(|c| c.id).collect();
        comps.sort();
        for id in comps {
            if let Some(c) = cx.snap.components.get(&id) {
                changes.push(Change::Component { before: Some(c.clone()), after: None });
            }
        }
        let mut stroke_ids: Vec<Id> = cx
            .snap
            .strokes
            .values()
            .filter(|s| s.parent.is_some_and(|p| removed_ids.contains(&p)) || s.members.iter().any(|m| removed_ids.contains(m)))
            .map(|s| s.id)
            .collect();
        stroke_ids.sort();
        for id in stroke_ids {
            let Some(s) = cx.snap.strokes.get(&id) else { continue };
            if s.parent.is_some_and(|p| removed_ids.contains(&p)) {
                changes.push(Change::Stroke { before: Some(s.clone()), after: None });
            } else {
                let members: Vec<Id> = s.members.iter().copied().filter(|m| !removed_ids.contains(m)).collect();
                let after = (!members.is_empty()).then(|| Stroke { members, ..s.clone() });
                changes.push(Change::Stroke { before: Some(s.clone()), after });
            }
        }
        // 已无任何白板实例的笔记：同时清理指向它与从它出发的包含关系，不留脏 Contains 边。
        let unplaced_nodes: HashSet<Id> = touched_nodes
            .iter()
            .copied()
            .filter(|&n| !cx.snap.instances.iter().any(|i| i.node == n && !removed_ids.contains(&i.id)))
            .collect();
        if !unplaced_nodes.is_empty() {
            let mut owners: Vec<Id> = cx
                .snap
                .relations
                .iter()
                .filter(|r| r.kind == RelationKind::Contains && (unplaced_nodes.contains(&r.to) || unplaced_nodes.contains(&r.from)))
                .map(|r| r.from)
                .collect();
            owners.sort();
            owners.dedup();
            for owner in owners {
                let before = note_of(cx.snap, owner);
                let mut after = before.clone();
                after.relations.retain(|r| !(r.kind == RelationKind::Contains && (unplaced_nodes.contains(&r.to) || unplaced_nodes.contains(&r.from))));
                if after.relations.len() != before.relations.len() {
                    changes.push(Change::Note { before: Some(before), after: Some(after) });
                }
            }
        }
        Ok(Plan::write(changes, json!({ "unplaced": ordered_removed })))
    }
}
