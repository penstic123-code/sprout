//! 空间父级和包含关系保持一致（design/space-build.md「一条不变式」）：`Engine::plan` 规划完调 `follow`，
//! `settle` = 对全库跑一遍 `reconcile`。界面、AI、CLI、MCP 都走这里，不各写一份。
//!
//! 约定：实例的 `pos` 是空间父级里的局部坐标；节点的框 = 它的第一个实例；
//! 节点的主父（"粘性"规则）= 它的实例现在所在框的节点——只要那个节点还是它的已确认容器就留在原框，
//! 否则换到第一个已确认容器。这样用户拖动（实例先变）和关系变化（关系先变）都以"现状"为准，不会来回打架。
//! 拖出到根空间 = 删掉它所有已确认容器里指向它的包含关系（出了框就不属于任何框），否则 settle 会把它拉回别的容器。

use std::collections::{HashMap, HashSet};

use kb_domain::{Change, Id, Instance, Note, Relation, RelationKind, RelationStatus, Snapshot};
use kb_layout::{
    place::{free_spot, push_apart, Rect},
    space::{Item, Spaces},
};

use crate::{
    commands::reaches,
    notes::{note_of, tidy},
    settings::SpaceSettings,
};

/// 推开兄弟的轮数上限（一圈圈往祖先推，数据再乱也停）。
const ROUNDS: usize = 8;

struct Work<'a> {
    snap: &'a Snapshot,
    changes: Vec<Change>,
    cfg: &'a SpaceSettings,
    /// 规划前的空间几何（算旧框的大小和换算坐标）；第一次用时才算。
    base: Option<Spaces>,
    /// 空间 → 里面的实例（放卡找兄弟用）；第一次用时才建，之后随改动更新。
    kids: Option<HashMap<Option<Id>, Vec<Id>>>,
    /// 节点 → 有关系的节点（放卡找最相关的兄弟）。
    adj: Option<HashMap<Id, Vec<Id>>>,
}

impl<'a> Work<'a> {
    fn new(snap: &'a Snapshot, changes: Vec<Change>, cfg: &'a SpaceSettings) -> Self {
        Work { snap, changes, cfg, base: None, kids: None, adj: None }
    }
}

pub fn follow(snap: &Snapshot, changes: &mut Vec<Change>, cfg: &SpaceSettings) -> Result<(), String> {
    let mut w = Work::new(snap, std::mem::take(changes), cfg);
    let r = w.follow();
    *changes = w.changes;
    r
}

/// 全库收拾一遍：包含关系和空间父级对不上的卡挪到该在的框里。
pub fn settle(snap: &Snapshot, cfg: &SpaceSettings) -> Result<Vec<Change>, String> {
    let mut w = Work::new(snap, Vec::new(), cfg);
    let mut nodes: Vec<Id> = snap.nodes.keys().copied().collect();
    nodes.sort();
    for n in nodes {
        w.reconcile(n);
    }
    w.push_grown();
    Ok(w.changes)
}

impl Work<'_> {
    fn follow(&mut self) -> Result<(), String> {
        let inst: Vec<(Option<Instance>, Option<Instance>)> = self
            .changes
            .iter()
            .filter_map(|c| if let Change::Instance { before, after } = c { Some((before.clone(), after.clone())) } else { None })
            .collect();
        let mut touched: Vec<Id> = self.relation_targets();
        // 第 4 条：父实例被删（或改成别的节点）→ 子实例挂到祖父，位置换算到祖父的坐标。
        for (before, after) in &inst {
            let Some(d) = before.as_ref().filter(|d| after.as_ref().is_none_or(|a| a.node != d.node)) else { continue };
            let kids: Vec<Id> = self.snap.instances.iter().filter(|k| k.parent == Some(d.id)).map(|k| k.id).collect();
            for k in kids {
                let Some(cur) = self.instance(k).filter(|c| c.parent == Some(d.id)) else { continue };
                let pos = self.base().convert(Some(d.id), d.parent, cur.pos);
                touched.push(cur.node);
                self.set_instance(Instance { parent: d.parent, pos, ..cur });
            }
        }
        // 第 1 条：实例换了空间父级 → 改包含关系；用户这一下是最直接的，不再按关系挪回去。
        let mut by_user: HashSet<Id> = HashSet::new();
        for (before, after) in &inst {
            let Some(a) = after else { continue };
            let old = match before {
                Some(b) if b.node == a.node && b.parent != a.parent => b.parent,
                None if a.parent.is_some() => None,
                _ => continue,
            };
            if self.first_instance(a.node).is_none_or(|f| f.id != a.id) {
                continue;
            }
            by_user.insert(a.node);
            let new_node = a.parent.map(|p| self.frame_node(p)).transpose()?;
            if let Some(f) = new_node
                && (f == a.node || reaches(self.snap, a.node, f))
            {
                return Err("不能拖进自己里面的框".into());
            }
            let old_node = old.and_then(|o| self.snap.instances.iter().find(|i| i.id == o)).map(|i| i.node);
            // 拖出到根空间 = 不属于任何框：所有已确认容器的那一条都删（只删旧框，之后 settle 会把卡拉回别的容器里）。
            let leave: Vec<Id> = if new_node.is_none() { self.containers(a.node) } else { old_node.into_iter().collect() };
            for o in leave {
                self.edit_note(o, |n| n.relations.retain(|r| !(r.kind == RelationKind::Contains && r.to == a.node)));
            }
            if let Some(f) = new_node {
                self.edit_note(f, |n| {
                    match n.relations.iter_mut().find(|r| r.kind == RelationKind::Contains && r.to == a.node) {
                        Some(r) => r.status = RelationStatus::Confirmed,
                        None => n.relations.push(Relation::new(f, a.node, RelationKind::Contains)),
                    }
                    *n = tidy(n.clone());
                });
            }
        }
        // 第 2 条：主父变了的节点，第一个实例换到新框里。
        touched.sort();
        touched.dedup();
        for n in touched.into_iter().filter(|n| !by_user.contains(n)) {
            self.reconcile(n);
        }
        self.push_grown();
        Ok(())
    }

    /// 这次改动里已确认的包含关系有变的节点（加了、删了、笔记整篇没了）。
    fn relation_targets(&self) -> Vec<Id> {
        let contains = |n: &Option<Note>| -> Vec<(Id, Id)> {
            n.iter().flat_map(|n| n.relations.iter()).filter(|r| r.kind == RelationKind::Contains && r.status == RelationStatus::Confirmed).map(|r| (r.from, r.to)).collect()
        };
        let mut out = Vec::new();
        for c in &self.changes {
            if let Change::Note { before, after } = c {
                let (b, a) = (contains(before), contains(after));
                out.extend(b.iter().filter(|e| !a.contains(e)).chain(a.iter().filter(|e| !b.contains(e))).map(|e| e.1));
            }
        }
        out
    }

    /// 让节点 `n` 的第一个实例所在的框和它的容器一致。
    fn reconcile(&mut self, n: Id) {
        let Some(inst) = self.first_instance(n) else { return };
        let containers = self.containers(n);
        let cur = inst.parent.and_then(|p| self.instance(p)).map(|p| p.node);
        let want = if cur.is_some_and(|c| containers.contains(&c)) { cur } else { containers.first().copied() };
        if want == cur && (want.is_some() || inst.parent.is_none()) {
            return;
        }
        match want {
            Some(w) => {
                let Some(frame) = self.first_instance(w) else { return };
                // 目标框在自己里面（数据乱了）就不动。
                let mut at = Some(frame.id);
                for _ in 0..64 {
                    match at {
                        Some(x) if x == inst.id => return,
                        Some(x) => at = self.instance(x).and_then(|i| i.parent),
                        None => break,
                    }
                }
                self.put_in(inst, Some(frame));
            }
            None => self.put_in(inst, None),
        }
    }

    /// 把实例放进框（None = 根空间）：框里放到最相关兄弟旁边的空处；到根空间保持位置，换算到世界坐标。
    fn put_in(&mut self, inst: Instance, frame: Option<Instance>) {
        let Some(f) = frame else {
            let pos = self.base().convert(inst.parent, None, inst.pos);
            let region = inst.region;
            self.move_in(inst, None, region, pos);
            return;
        };
        let kids = self.kids().get(&Some(f.id)).cloned().unwrap_or_default();
        let near_nodes = self.adj().get(&inst.node).cloned().unwrap_or_default();
        let mut rects: Vec<(Id, [f64; 2], Rect)> = Vec::new();
        for k in kids.into_iter().filter(|&k| k != inst.id) {
            if let Some(k) = self.instance(k) {
                let s = self.base().size_or(k.id, k.size);
                rects.push((k.node, k.pos, Rect { c: k.pos, s }));
            }
        }
        let near = rects.iter().find(|(n, _, _)| near_nodes.contains(n)).map_or([0.0; 2], |r| r.1);
        let size = self.base().size_or(inst.id, inst.size);
        let taken: Vec<Rect> = rects.iter().map(|r| r.2).collect();
        let pos = free_spot(near, size, &taken, self.cfg.pad);
        self.move_in(inst, Some(f.id), f.region, pos);
    }

    fn move_in(&mut self, inst: Instance, parent: Option<Id>, region: Id, pos: [f64; 2]) {
        let kids = self.kids();
        kids.entry(inst.parent).or_default().retain(|k| *k != inst.id);
        kids.entry(parent).or_default().push(inst.id);
        self.set_instance(Instance { parent, region, pos, ..inst });
    }

    /// 第 5 条：长大了的框压到同层兄弟，沿祖先一层层往外推。
    fn push_grown(&mut self) {
        if self.changes.iter().all(|c| !matches!(c, Change::Instance { .. })) {
            return;
        }
        let g = self.cfg.geometry();
        for _ in 0..ROUNDS {
            let items = self.items();
            let after = Spaces::new(&items, g);
            let mut moved = false;
            for it in &items {
                let (a, b) = (after.size(it.id), self.base().size(it.id));
                if after.frame(it.id).is_none() || (0..2).all(|i| a[i] <= b[i] + 1e-6) {
                    continue;
                }
                let sibs: Vec<(Id, Rect)> = items.iter().filter(|s| s.parent == it.parent && s.id != it.id).map(|s| (s.id, Rect { c: s.pos, s: after.size(s.id) })).collect();
                for (id, c) in push_apart(Rect { c: it.pos, s: a }, &sibs, self.cfg.pad) {
                    if let Some(i) = self.instance(id) {
                        self.set_instance(Instance { pos: c, ..i });
                        moved = true;
                    }
                }
            }
            if !moved {
                break;
            }
        }
    }

    // ---- 当前的样子 = 快照 + 这次的改动（后写的覆盖先写的） ----

    fn instance(&self, id: Id) -> Option<Instance> {
        for c in self.changes.iter().rev() {
            if let Change::Instance { before, after } = c
                && before.as_ref().or(after.as_ref()).is_some_and(|i| i.id == id)
            {
                return after.clone();
            }
        }
        self.snap.instances.binary_search_by_key(&id, |i| i.id).ok().map(|i| self.snap.instances[i].clone())
    }

    fn set_instance(&mut self, new: Instance) {
        for c in self.changes.iter_mut() {
            if let Change::Instance { before, after } = c
                && before.as_ref().or(after.as_ref()).is_some_and(|i| i.id == new.id)
            {
                *after = Some(new);
                return;
            }
        }
        let before = self.snap.instances.binary_search_by_key(&new.id, |i| i.id).ok().map(|i| self.snap.instances[i].clone());
        self.changes.push(Change::Instance { before, after: Some(new) });
    }

    /// 所有实例（快照里没被这次改动盖掉的 + 改动里留下的）。
    fn items(&self) -> Vec<Item> {
        let over: HashSet<Id> = self.changes.iter().filter_map(|c| if let Change::Instance { before, after } = c { before.as_ref().or(after.as_ref()).map(|i| i.id) } else { None }).collect();
        let mine = self.snap.instances.iter().filter(|i| !over.contains(&i.id)).cloned();
        let new = self.changes.iter().filter_map(|c| if let Change::Instance { after: Some(a), .. } = c { Some(a.clone()) } else { None });
        mine.chain(new).map(|i| Item { id: i.id, parent: i.parent, pos: i.pos, size: i.size }).collect()
    }

    /// 节点的第一个实例（id 最小的，同 `tree.rs`）。
    fn first_instance(&self, node: Id) -> Option<Instance> {
        let old = self.snap.instances.iter().filter(|i| i.node == node).filter_map(|i| self.instance(i.id)).filter(|i| i.node == node);
        let new = self.changes.iter().filter_map(|c| if let Change::Instance { after: Some(a), .. } = c { Some(a.clone()) } else { None }).filter(|a| a.node == node);
        old.chain(new).min_by_key(|i| i.id)
    }

    fn frame_node(&self, instance: Id) -> Result<Id, String> {
        self.instance(instance).map(|i| i.node).ok_or_else(|| "找不到这个框".to_string())
    }

    fn note(&self, id: Id) -> Option<Note> {
        for c in self.changes.iter().rev() {
            if let Change::Note { before, after } = c
                && before.as_ref().or(after.as_ref()).is_some_and(|n| n.node.id == id)
            {
                return after.clone();
            }
        }
        self.snap.nodes.contains_key(&id).then(|| note_of(self.snap, id))
    }

    fn edit_note(&mut self, id: Id, f: impl FnOnce(&mut Note)) {
        let Some(mut n) = self.note(id) else { return };
        f(&mut n);
        for c in self.changes.iter_mut() {
            if let Change::Note { before, after } = c
                && before.as_ref().or(after.as_ref()).is_some_and(|x| x.node.id == id)
            {
                *after = Some(n);
                return;
            }
        }
        self.changes.push(Change::Note { before: Some(note_of(self.snap, id)), after: Some(n) });
    }

    /// 节点的已确认容器：快照里没被这次改动的笔记盖掉的，加上改动里的笔记写的。
    fn containers(&self, n: Id) -> Vec<Id> {
        let changed: HashSet<Id> = self.changes.iter().filter_map(|c| if let Change::Note { before, after } = c { before.as_ref().or(after.as_ref()).map(|x| x.node.id) } else { None }).collect();
        let ok = |r: &&Relation| r.to == n && r.kind == RelationKind::Contains && r.status == RelationStatus::Confirmed;
        let old = self.snap.relations.iter().filter(ok).filter(|r| !changed.contains(&r.from)).map(|r| r.from);
        let new = self.changes.iter().filter_map(|c| if let Change::Note { after: Some(a), .. } = c { Some(a) } else { None }).flat_map(|a| a.relations.iter()).filter(ok).map(|r| r.from);
        old.chain(new).filter(|f| *f != n).collect()
    }

    fn base(&mut self) -> &Spaces {
        let (snap, g) = (self.snap, self.cfg.geometry());
        self.base.get_or_insert_with(|| Spaces::new(&snap.instances.iter().map(|i| Item { id: i.id, parent: i.parent, pos: i.pos, size: i.size }).collect::<Vec<_>>(), g))
    }

    fn kids(&mut self) -> &mut HashMap<Option<Id>, Vec<Id>> {
        if self.kids.is_none() {
            let mut m: HashMap<Option<Id>, Vec<Id>> = HashMap::new();
            for it in self.items() {
                m.entry(it.parent).or_default().push(it.id);
            }
            self.kids = Some(m);
        }
        self.kids.as_mut().expect("刚建好")
    }

    fn adj(&mut self) -> &HashMap<Id, Vec<Id>> {
        let snap = self.snap;
        self.adj.get_or_insert_with(|| {
            let mut m: HashMap<Id, Vec<Id>> = HashMap::new();
            for r in snap.relations.iter().filter(|r| r.status != RelationStatus::Rejected) {
                m.entry(r.from).or_default().push(r.to);
                m.entry(r.to).or_default().push(r.from);
            }
            m
        })
    }
}
