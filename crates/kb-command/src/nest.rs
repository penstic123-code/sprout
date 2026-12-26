//! 空间父级和包含关系保持一致（design/space-build.md「一条不变式」）：`Engine::plan` 规划完调 `follow`，
//! `settle` = 对全库每个节点跑一遍 `reconcile`（不走 `follow`：它自己挪的实例不是用户拖动，不改笔记）。
//! 界面、AI、CLI、MCP 都走这里，不各写一份。
//!
//! 约定：实例的 `pos` 是空间父级里的局部坐标；节点的框 = 它的第一个实例。
//! 节点的主父（"粘性"规则）= 它的实例现在所在框的节点——只要那个节点还是它的已确认容器就留在原框，
//! 否则换到第一个已确认容器。这样用户拖动（实例先变）和关系变化（关系先变）都以"现状"为准，不会来回打架。
//! 往深处走：已确认容器里有框落在主父的框里面的（框里长出的主题收它的成员），取嵌得最深的那个；
//! 否则框里的主题永远收不到已经在外层框里的成员。
//! 拖出到根空间 = 删掉它所有已确认容器里指向它的包含关系（出了框就不属于任何框），否则 settle 会把它拉回别的容器。

use std::collections::{HashMap, HashSet};

use kb_domain::{Change, Id, Instance, Note, Relation, RelationKind, RelationStatus, Snapshot, Stroke};
use kb_layout::{
    place::Rect,
    room::room,
    space::{chain, Item, Spaces},
};

use crate::{
    commands::relocate,
    notes::{makes_cycle, note_of, tidy},
    measure::{Geo, Sizes},
};

struct Work<'a> {
    snap: &'a Snapshot,
    changes: Vec<Change>,
    cfg: Geo<'a>,
    /// 这次写入前后每张卡量出来多大（measure.rs）：框长多大、放卡量兄弟都按它，不按槽估。
    sizes: &'a Sizes,
    /// 实例 id / 节点 id → 它在 `changes` 里的下标：查"现在的样子"不用每次从头扫一遍改动。
    inst_at: HashMap<Id, usize>,
    note_at: HashMap<Id, usize>,
    /// 规划前整个库的空间几何（换算坐标、放卡时量兄弟）；第一次用时才算。
    base: Option<Spaces>,
    /// 空间 → 里面的实例；第一次用时才建，`set_instance` 换父级时跟着改。
    kids: Option<HashMap<Option<Id>, Vec<Id>>>,
    /// 规划前（快照里）框 → 里面的实例：判断框长没长大时只量改动前那棵子树，不建整个库的几何（B-S19）。
    old_kids: Option<HashMap<Id, Vec<Id>>>,
    /// 节点 → 它的第一个实例（id 最小，同 `tree.rs`）。这里只挪实例、不新建不删除不换节点，建好后一直有效。
    firsts: Option<HashMap<Id, Id>>,
    /// 节点 → 已确认容器（快照里关系的顺序在前，改动里的笔记接在后面）；改笔记时作废，下次用时重建。
    holders: Option<HashMap<Id, Vec<Id>>>,
    /// 节点 → 有关系的节点（放卡找最相关的兄弟）。
    adj: Option<HashMap<Id, Vec<Id>>>,
    /// 这次已经换了空间的笔迹、组件（不重复改）。
    rehomed: HashSet<Id>,
}

pub fn follow(snap: &Snapshot, changes: &mut Vec<Change>, cfg: Geo, sizes: &Sizes) -> Result<(), String> {
    let mut w = Work::new(snap, std::mem::take(changes), cfg, sizes);
    let r = w.follow();
    *changes = w.changes;
    r
}

/// 全库收拾一遍：包含关系和空间父级对不上的卡挪到该在的框里。只挪位置，不改笔记；数据再乱（包含关系成环）也不报错。
pub fn settle(snap: &Snapshot, cfg: Geo) -> Vec<Change> {
    // 只挪位置、不改字：前后量出来一样大。
    let now = cfg.ruler(snap).all();
    let sizes = Sizes { before: now.clone(), after: now };
    let mut w = Work::new(snap, Vec::new(), cfg, &sizes);
    let mut nodes: Vec<Id> = snap.nodes.keys().copied().collect();
    nodes.sort();
    for n in nodes {
        w.reconcile(n);
    }
    w.hold_still();
    w.changes
}

impl<'a> Work<'a> {
    fn new(snap: &'a Snapshot, changes: Vec<Change>, cfg: Geo<'a>, sizes: &'a Sizes) -> Self {
        let (mut inst_at, mut note_at) = (HashMap::new(), HashMap::new());
        for (k, c) in changes.iter().enumerate() {
            match c {
                Change::Instance { before, after } => _ = before.as_ref().or(after.as_ref()).map(|i| inst_at.insert(i.id, k)),
                Change::Note { before, after } => _ = before.as_ref().or(after.as_ref()).map(|n| note_at.insert(n.node.id, k)),
                _ => {}
            }
        }
        // 已经被删的笔迹、组件不再挂到上一层（同一个对象一次操作只出一条改动）。
        let rehomed = changes.iter().filter_map(|c| match c {
            Change::Stroke { before: Some(s), after: None } => Some(s.id),
            Change::Component { before: Some(c), after: None } => Some(c.id),
            _ => None,
        });
        let rehomed = rehomed.collect();
        Work { snap, changes, cfg, sizes, inst_at, note_at, base: None, kids: None, old_kids: None, firsts: None, holders: None, adj: None, rehomed }
    }

    fn follow(&mut self) -> Result<(), String> {
        let inst: Vec<(Option<Instance>, Option<Instance>)> = self
            .changes
            .iter()
            .filter_map(|c| if let Change::Instance { before, after } = c { Some((before.clone(), after.clone())) } else { None })
            .collect();
        let mut touched: Vec<Id> = self.relation_targets();
        // 第 4 条：父实例被删（或改成别的节点）→ 子实例、框里的笔迹和组件挂到祖父，位置换算到祖父的坐标。
        for (before, after) in &inst {
            let Some(d) = before.as_ref().filter(|d| after.as_ref().is_none_or(|a| a.node != d.node)) else { continue };
            for k in self.kids_of(Some(d.id)) {
                let Some(cur) = self.instance(k).filter(|c| c.parent == Some(d.id)) else { continue };
                let pos = self.base().convert(Some(d.id), d.parent, cur.pos);
                touched.push(cur.node);
                self.set_instance(Instance { parent: d.parent, pos, ..cur });
            }
            self.rehome(d.id, d.parent);
        }
        // 第 1 条：实例换了空间父级 → 改包含关系；用户这一下是最直接的，不再按关系挪回去。
        let mut by_user: HashSet<Id> = HashSet::new();
        for (before, after) in &inst {
            let Some(a) = after else { continue };
            let old = match before {
                Some(b) if b.node == a.node && b.parent != a.parent => b.parent,
                None if a.parent.is_some() => None,
                // 根空间里新建的实例：卡已有已确认容器的，下面第 2 条当场收进框，不等下次打开。
                None => {
                    touched.push(a.node);
                    continue;
                }
                _ => continue,
            };
            if self.first_instance(a.node).is_none_or(|f| f.id != a.id) {
                continue;
            }
            by_user.insert(a.node);
            let new_node = a.parent.map(|p| self.frame_node(p)).transpose()?;
            if new_node == Some(a.node) {
                return Err("不能拖进自己里面的框".into());
            }
            let old_node = old.and_then(|o| self.snap_instance(o)).map(|i| i.node);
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
                // 成环要看"快照 + 本次已有的改动"：同一次操作里前面的改动可能已经加了别的包含边。
                if makes_cycle(self.snap, &self.changes, f) {
                    return Err("不能拖进自己里面的框".into());
                }
            }
        }
        // 第 2 条：主父变了的节点，第一个实例换到新框里。
        touched.sort();
        touched.dedup();
        for n in touched.into_iter().filter(|n| !by_user.contains(n)) {
            self.reconcile(n);
        }
        // 原先是框（有子项）的实例被搬空或删空子卡后，保持为子白板（kind = group）并留住白板宽，不退化成普通卡片。
        self.keep_emptied_boards(&inst);
        self.follow_members();
        self.hold_still();
        Ok(())
    }

    fn keep_emptied_boards(&mut self, inst: &[(Option<Instance>, Option<Instance>)]) {
        let mut old_parents: Vec<Id> = inst
            .iter()
            .filter_map(|(before, after)| {
                let p = before.as_ref()?.parent?;
                (after.as_ref().is_none_or(|a| a.parent != Some(p))).then_some(p)
            })
            .collect();
        old_parents.sort();
        old_parents.dedup();
        for p in old_parents {
            let Some(parent_inst) = self.instance(p) else { continue };
            if !self.kids_of(Some(p)).is_empty() {
                continue;
            }
            let node_id = parent_inst.node;
            if self.note(node_id).is_some_and(|n| !kb_domain::board::is_board(&n.node)) {
                self.edit_note(node_id, |n| n.node.kind = kb_domain::board::KIND.into());
            }
        }
    }

    /// 空间 `from`（框的实例）里的笔迹和组件换到 `to`（None = 根空间），点按两个空间的几何换算。
    fn rehome(&mut self, from: Id, to: Option<Id>) {
        let snap = self.snap;
        let strokes: Vec<&Stroke> = snap.strokes.values().filter(|s| s.parent == Some(from) && !self.rehomed.contains(&s.id)).collect();
        let comps: Vec<_> = snap.components.values().filter(|c| c.parent == Some(from) && !self.rehomed.contains(&c.id)).collect();
        let sp = self.base();
        let mut out = Vec::new();
        for s in strokes {
            let mut n = s.clone();
            n.parent = to;
            n.remap(|q| sp.convert(Some(from), to, q));
            out.push((s.id, Change::Stroke { before: Some(s.clone()), after: Some(n) }));
        }
        for c in comps {
            let n = kb_domain::Component { parent: to, pos: sp.convert(Some(from), to, c.pos), ..c.clone() };
            out.push((c.id, Change::Component { before: Some(c.clone()), after: Some(n) }));
        }
        for (id, c) in out {
            self.rehomed.insert(id);
            self.changes.push(c);
        }
    }

    /// 跟着卡的笔迹：成员（这次换了空间的）都落到同一个新空间，笔迹也跟过去；成员分散在几个空间的不动。
    fn follow_members(&mut self) {
        let moved: HashSet<Id> = self
            .changes
            .iter()
            .filter_map(|c| match c {
                Change::Instance { before: Some(b), after: Some(a) } if b.parent != a.parent => Some(a.id),
                _ => None,
            })
            .collect();
        if moved.is_empty() {
            return;
        }
        let snap = self.snap;
        let mut todo: Vec<(&Stroke, Option<Id>)> = Vec::new();
        for s in snap.strokes.values().filter(|s| s.members.iter().any(|m| moved.contains(m)) && !self.rehomed.contains(&s.id)) {
            let spaces: HashSet<Option<Id>> = s.members.iter().filter_map(|&m| self.instance(m)).map(|i| i.parent).collect();
            let mut it = spaces.into_iter();
            if let (Some(to), None) = (it.next(), it.next())
                && to != s.parent
            {
                todo.push((s, to));
            }
        }
        for (s, to) in todo {
            let mut n = s.clone();
            n.parent = to;
            let sp = self.base();
            n.remap(|q| sp.convert(s.parent, to, q));
            self.rehomed.insert(s.id);
            self.changes.push(Change::Stroke { before: Some(s.clone()), after: Some(n) });
        }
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
        let cs = self.containers(n);
        let cur = inst.parent.and_then(|p| self.instance(p)).map(|p| p.node);
        let base = if cur.is_some_and(|c| cs.contains(&c)) { cur } else { cs.first().copied() };
        let target = match base {
            None => None,
            // 找不到能放的框（容器不在白板上，或框在自己里面）就不动。
            Some(b) => match self.deepest(&cs, b, inst.id) {
                Some(t) => Some(t),
                None => return,
            },
        };
        match target {
            None if inst.parent.is_none() => {}
            None => self.put_in(inst, None),
            Some((node, _)) if Some(node) == cur => {}
            Some((_, frame)) => self.put_in(inst, Some(frame)),
        }
    }

    /// 已确认容器 `cs` 里，框落在容器 `b` 的框里面（含 `b` 自己）的，取嵌得最深的那个：(节点, 框)。
    /// 框在实例 `me` 自己里面的不算（数据乱了也不成环）。
    fn deepest(&mut self, cs: &[Id], b: Id, me: Id) -> Option<(Id, Instance)> {
        let top = self.first_instance(b)?.id;
        let mut best: Option<(usize, Id, Instance)> = None;
        for &c in cs {
            let Some(f) = self.first_instance(c) else { continue };
            let up = self.chain(f.id);
            if up.contains(&me) || !up.contains(&top) {
                continue;
            }
            if best.as_ref().is_none_or(|(d, _, _)| up.len() > *d) {
                best = Some((up.len(), c, f));
            }
        }
        best.map(|(_, c, f)| (c, f))
    }

    /// 实例自己和它往上的一串空间父级。
    fn chain(&self, id: Id) -> Vec<Id> {
        chain(Some(id), |x| self.instance(x).and_then(|i| i.parent)).collect()
    }

    /// 把实例放进框（None = 根空间）：框里放到最相关兄弟旁边的空处（没有相关的就在兄弟们中间找）；到根空间保持位置，换算到世界坐标。
    fn put_in(&mut self, inst: Instance, frame: Option<Instance>) {
        let Some(f) = frame else {
            let pos = self.base().convert(inst.parent, None, inst.pos);
            self.set_instance(Instance { parent: None, pos, ..inst });
            return;
        };
        let near_nodes = self.adj().get(&inst.node).cloned().unwrap_or_default();
        // 要放进去的空间和往外每一层里摆着的东西（根空间只算在地图上的，R1）；找位置和让地方都交给 `room`。
        let mut rects: HashMap<Option<Id>, Vec<(Id, Rect)>> = HashMap::new();
        let spaces: Vec<Option<Id>> = self.chain(f.id).into_iter().map(Some).chain([None]).collect();
        for space in spaces {
            let mut here = Vec::new();
            for k in self.kids_of(space).into_iter().filter(|&k| k != inst.id) {
                let Some(k) = self.instance(k).filter(|k| space.is_some() || kb_domain::board::on_map(self.snap, k)) else { continue };
                here.push((k.id, Rect { c: k.pos, s: self.size_of(&k) }));
            }
            rects.insert(space, here);
        }
        let levels = self.base().levels(Some(f.id), |p| rects.get(&p).cloned().unwrap_or_default());
        let mine = &levels[0].sibs;
        let centre = if mine.is_empty() { [0.0; 2] } else { [0, 1].map(|a| mine.iter().map(|r| r.1.c[a]).sum::<f64>() / mine.len() as f64) };
        let near = mine.iter().find(|(k, _)| self.instance(*k).is_some_and(|k| near_nodes.contains(&k.node))).map_or(centre, |r| r.1.c);
        let size = self.size_of(&inst);
        // 只取位置：关系变了把卡收进框不是"AI 加东西"，邻居压着就压着，不自动推（design/space-build.md 第 5 条；要推按"让开"）。
        let got = room(&levels, size, near, self.cfg.pad, &HashSet::new());
        self.relocate(Instance { parent: Some(f.id), region: f.region, pos: got.pos, ..inst });
    }

    /// 实例换进另一块白板的框：和收回架子同一处 `move_::relocate`，一层层往里的子实例、组件、笔迹跟着换区域（框里的东西和框在同一块白板上）。
    fn relocate(&mut self, new: Instance) {
        let Some(old) = self.snap_instance(new.id) else { return self.set_instance(new) };
        let region = new.region;
        let moved = relocate(self.snap, old, new.clone());
        self.set_instance(new);
        for c in moved.into_iter().skip(1) {
            match c {
                Change::Instance { after: Some(a), .. } => {
                    if let Some(now) = self.instance(a.id) {
                        self.set_instance(Instance { region, ..now });
                    }
                }
                Change::Component { before: Some(b), .. } if self.rehomed.insert(b.id) => self.changes.push(Change::Component { before: Some(b.clone()), after: Some(kb_domain::Component { region, ..b }) }),
                Change::Stroke { before: Some(b), .. } if self.rehomed.insert(b.id) => self.changes.push(Change::Stroke { before: Some(b.clone()), after: Some(Stroke { region, ..b }) }),
                _ => {}
            }
        }
    }

    /// 第 5 条：白板只扩大不缩小、里面的东西在世界里不动。
    /// 卡片移入/移出/在框内移动时，取"改动前框的矩形"与"当前子项外接框（含留白）"的并集作为新尺寸并写回 `size`：
    /// 卡片留在框内或移出框时，并集就是旧矩形（大小和位置完全不变）；卡片超出某条边时，只向那一侧扩大，
    /// 同步调整框中心并把框内直接子项（实例、笔迹、组件）平移 `-new_origin`，让框的局部 `[0, 0]` 始终对准新中心、
    /// 所有留在框里的内容在世界坐标里纹丝不动。整块的板（`board::whole`）除外：它里面的局部坐标就是镜头的坐标。
    fn hold_still(&mut self) {
        let mut seeds: Vec<Id> = Vec::new();
        for c in &self.changes {
            let Change::Instance { before, after } = c else { continue };
            // 只换了区域的（框搬到别的白板、收回收集盒时跟着框走的后代）不算在框里挪动：它们在框里纹丝没动，
            // 拿来当种子会把一路的框重算、写回尺寸、平移里面的东西，收回再摆回就不再是原样。
            if let (Some(b), Some(a)) = (before, after)
                && (b.parent, b.pos, b.size) == (a.parent, a.pos, a.size)
            {
                continue;
            }
            seeds.extend(before.iter().chain(after.iter()).filter_map(|i| i.parent));
        }
        if seeds.is_empty() {
            return;
        }
        let mut depth: HashMap<Id, usize> = HashMap::new();
        for s in seeds {
            let up = self.chain(s);
            let n = up.len();
            up.into_iter().enumerate().for_each(|(k, id)| _ = depth.insert(id, n - 1 - k));
        }
        let mut order: Vec<(usize, Id)> = depth.iter().map(|(&id, &d)| (d, id)).collect();
        order.sort_by(|a, b| b.cmp(a));
        let g = self.cfg.geometry();
        let scale = g.scale;
        for (_, id) in order {
            let Some(it) = self.instance(id) else { continue };
            // 整块的板（独立地图、收集盒单张、读书白板：board::whole）没有外层白板，打开时镜头直接用它里面的局部坐标看；
            // 照普通框平移回中心，"世界里不动"保的是一个没人看的外层，镜头下整张板却跳走了（新卡跳出画面就被当空卡删掉）。
            // 它的大小、中心也没处画，所以不长、不平移；收回到白板上成了普通框，下一次改动再照常长。
            if kb_domain::board::whole(&it) {
                continue;
            }
            let Some(was) = self.frame_of(id, false) else { continue };
            let resized = self.snap_instance(id).is_some_and(|b| b.size != it.size);
            if resized {
                let Some(now) = self.frame_of(id, true) else { continue };
                let d = [now.origin[0] - was.origin[0], now.origin[1] - was.origin[1]];
                if d[0].abs() >= 1e-9 || d[1].abs() >= 1e-9 {
                    let pos = [it.pos[0] + d[0] * scale, it.pos[1] + d[1] * scale];
                    self.set_instance(Instance { pos, ..it });
                }
                continue;
            }
            let kids = self.kids_of(Some(id));
            if kids.is_empty() {
                if it.size.is_none_or(|s| (s[0] - was.body[0]).abs() >= 1e-9 || (s[1] - was.body[1]).abs() >= 1e-9) {
                    self.set_instance(Instance { size: Some(was.body), ..it });
                }
                continue;
            }
            let sp = self.subtree(id, true);
            let (mut lo, mut hi) = ([f64::INFINITY; 2], [f64::NEG_INFINITY; 2]);
            for &k in &kids {
                let Some(ki) = self.instance(k) else { continue };
                let z = sp.size(k);
                for a in 0..2 {
                    lo[a] = lo[a].min(ki.pos[a] - z[a] / 2.0);
                    hi[a] = hi[a].max(ki.pos[a] + z[a] / 2.0);
                }
            }
            let pad = g.pad_for(it.pad);
            // 扩大只算框身（`size` 存它）；顶上的名字版面跟着框身重算。
            let old_centre = was.body_origin(scale);
            let old_half = [was.body[0] / (2.0 * scale), was.body[1] / (2.0 * scale)];
            let old_lo = [old_centre[0] - old_half[0], old_centre[1] - old_half[1]];
            let old_hi = [old_centre[0] + old_half[0], old_centre[1] + old_half[1]];
            let need_lo = [lo[0] - pad / scale, lo[1] - pad / scale];
            let need_hi = [hi[0] + pad / scale, hi[1] + pad / scale];
            let u_lo = [old_lo[0].min(need_lo[0]), old_lo[1].min(need_lo[1])];
            let u_hi = [old_hi[0].max(need_hi[0]), old_hi[1].max(need_hi[1])];
            let new_size = [((u_hi[0] - u_lo[0]) * scale).max(g.slot[0]), ((u_hi[1] - u_lo[1]) * scale).max(g.slot[1])];
            let new_origin = [(u_lo[0] + u_hi[0]) / 2.0, (u_lo[1] + u_hi[1]) / 2.0];
            // 实例的 pos 是整个框的中心：它比框身中心（new_origin）高半条版面，版面高随新框身重算。
            let d = [(new_origin[0] - was.origin[0]) * scale, (new_origin[1] - was.origin[1]) * scale - g.band(new_size) / 2.0];
            let new_pos = [it.pos[0] + d[0], it.pos[1] + d[1]];
            let moved = d[0].abs() >= 1e-9 || d[1].abs() >= 1e-9;
            let sized = it.size.is_none_or(|s| (s[0] - new_size[0]).abs() >= 1e-9 || (s[1] - new_size[1]).abs() >= 1e-9);
            if moved || sized {
                self.set_instance(Instance { pos: new_pos, size: Some(new_size), ..it });
            }
            if new_origin[0].abs() >= 1e-9 || new_origin[1].abs() >= 1e-9 {
                self.shift_contents(id, [-new_origin[0], -new_origin[1]]);
            }
        }
    }

    /// 把框 `frame` 里所有直接子项（实例、笔迹、组件）的局部坐标整体平移 `delta`，保持它们在世界里的位置不变。
    fn shift_contents(&mut self, frame: Id, delta: [f64; 2]) {
        for k in self.kids_of(Some(frame)) {
            if let Some(ki) = self.instance(k) {
                let pos = [ki.pos[0] + delta[0], ki.pos[1] + delta[1]];
                self.set_instance(Instance { pos, ..ki });
            }
        }
        let mut seen_strokes = HashSet::new();
        let mut seen_comps = HashSet::new();
        for c in &mut self.changes {
            match c {
                Change::Stroke { after: Some(s), .. } if s.parent == Some(frame) => {
                    s.remap(|q| [q[0] + delta[0], q[1] + delta[1]]);
                    seen_strokes.insert(s.id);
                }
                Change::Stroke { before: Some(s), after: None } => _ = seen_strokes.insert(s.id),
                Change::Component { after: Some(c), .. } if c.parent == Some(frame) => {
                    c.pos = [c.pos[0] + delta[0], c.pos[1] + delta[1]];
                    seen_comps.insert(c.id);
                }
                Change::Component { before: Some(c), after: None } => _ = seen_comps.insert(c.id),
                _ => {}
            }
        }
        let strokes: Vec<Stroke> = self.snap.strokes.values().filter(|s| s.parent == Some(frame) && !seen_strokes.contains(&s.id)).cloned().collect();
        for s in strokes {
            let mut n = s.clone();
            n.remap(|q| [q[0] + delta[0], q[1] + delta[1]]);
            self.changes.push(Change::Stroke { before: Some(s), after: Some(n) });
        }
        let comps: Vec<kb_domain::Component> = self.snap.components.values().filter(|c| c.parent == Some(frame) && !seen_comps.contains(&c.id)).cloned().collect();
        for c in comps {
            let n = kb_domain::Component { pos: [c.pos[0] + delta[0], c.pos[1] + delta[1]], ..c.clone() };
            self.changes.push(Change::Component { before: Some(c), after: Some(n) });
        }
    }

    /// 只算 `id` 这一棵子树的几何（B-S19）。`now`：按这次改动后的样子；否则按改动前的快照。
    fn subtree(&mut self, id: Id, now: bool) -> Spaces {
        let (mut items, mut seen, mut stack) = (Vec::new(), HashSet::new(), vec![id]);
        while let Some(x) = stack.pop() {
            let i = if now { self.instance(x) } else { self.snap_instance(x).cloned() };
            let Some(i) = i.filter(|_| seen.insert(x)) else { continue };
            let frame = if now {
                self.note(i.node).is_some_and(|n| kb_domain::board::is_board(&n.node))
            } else {
                self.snap.nodes.get(&i.node).is_some_and(kb_domain::board::is_board)
            };
            let measured = if now { &self.sizes.after } else { &self.sizes.before };
            items.push(Item { id: i.id, parent: i.parent, pos: i.pos, size: measured.get(&i.id).copied().or(i.size), pad: i.pad, frame });
            stack.extend(if now { self.kids_of(Some(x)) } else { self.old_kids_of(x) });
        }
        Spaces::new(&items, self.cfg.geometry())
    }

    fn frame_of(&mut self, id: Id, now: bool) -> Option<kb_layout::space::Frame> {
        self.subtree(id, now).frame(id).copied()
    }

    fn old_kids_of(&mut self, frame: Id) -> Vec<Id> {
        let snap = self.snap;
        let m = self.old_kids.get_or_insert_with(|| {
            let mut m: HashMap<Id, Vec<Id>> = HashMap::new();
            snap.instances.iter().for_each(|i| _ = i.parent.map(|p| m.entry(p).or_default().push(i.id)));
            m
        });
        m.get(&frame).cloned().unwrap_or_default()
    }

    // ---- 当前的样子 = 快照 + 这次的改动（后写的覆盖先写的） ----

    fn snap_instance(&self, id: Id) -> Option<&'a Instance> {
        self.snap.instance(id)
    }

    fn instance(&self, id: Id) -> Option<Instance> {
        match self.inst_at.get(&id) {
            Some(&k) => match &self.changes[k] {
                Change::Instance { after, .. } => after.clone(),
                _ => None,
            },
            None => self.snap_instance(id).cloned(),
        }
    }

    fn set_instance(&mut self, new: Instance) {
        let old = self.instance(new.id).map(|i| i.parent);
        if let Some(kids) = self.kids.as_mut()
            && old != Some(new.parent)
        {
            if let Some(o) = old {
                kids.entry(o).or_default().retain(|k| *k != new.id);
            }
            kids.entry(new.parent).or_default().push(new.id);
        }
        match self.inst_at.get(&new.id) {
            Some(&k) => {
                if let Change::Instance { after, .. } = &mut self.changes[k] {
                    *after = Some(new);
                }
            }
            None => {
                let before = self.snap_instance(new.id).cloned();
                self.inst_at.insert(new.id, self.changes.len());
                self.changes.push(Change::Instance { before, after: Some(new) });
            }
        }
    }

    /// 现在所有的实例：快照里没被改动盖掉的 + 改动里留下的。
    fn current(&self) -> impl Iterator<Item = &Instance> + '_ {
        let old = self.snap.instances.iter().filter(|i| !self.inst_at.contains_key(&i.id));
        let new = self.changes.iter().enumerate().filter_map(|(k, c)| match c {
            Change::Instance { after: Some(a), .. } if self.inst_at.get(&a.id) == Some(&k) => Some(a),
            _ => None,
        });
        old.chain(new)
    }

    fn kids_of(&mut self, parent: Option<Id>) -> Vec<Id> {
        if self.kids.is_none() {
            let mut m: HashMap<Option<Id>, Vec<Id>> = HashMap::new();
            self.current().for_each(|i| m.entry(i.parent).or_default().push(i.id));
            self.kids = Some(m);
        }
        self.kids.as_ref().and_then(|m| m.get(&parent)).cloned().unwrap_or_default()
    }

    fn first_instance(&mut self, node: Id) -> Option<Instance> {
        if self.firsts.is_none() {
            let mut m: HashMap<Id, Id> = HashMap::new();
            self.current().for_each(|i| _ = m.entry(i.node).and_modify(|f| *f = (*f).min(i.id)).or_insert(i.id));
            self.firsts = Some(m);
        }
        let id = *self.firsts.as_ref()?.get(&node)?;
        self.instance(id)
    }

    fn frame_node(&self, instance: Id) -> Result<Id, String> {
        self.instance(instance).map(|i| i.node).ok_or_else(|| "找不到这个框".to_string())
    }

    fn note(&self, id: Id) -> Option<Note> {
        match self.note_at.get(&id) {
            Some(&k) => match &self.changes[k] {
                Change::Note { after, .. } => after.clone(),
                _ => None,
            },
            None => self.snap.nodes.contains_key(&id).then(|| note_of(self.snap, id)),
        }
    }

    /// 改一篇笔记；改完和原来一样就不记改动。
    fn edit_note(&mut self, id: Id, f: impl FnOnce(&mut Note)) {
        let Some(before) = self.note(id) else { return };
        let mut n = before.clone();
        f(&mut n);
        if n == before {
            return;
        }
        self.holders = None;
        match self.note_at.get(&id) {
            Some(&k) => {
                if let Change::Note { after, .. } = &mut self.changes[k] {
                    *after = Some(n);
                }
            }
            None => {
                self.note_at.insert(id, self.changes.len());
                self.changes.push(Change::Note { before: Some(before), after: Some(n) });
            }
        }
    }

    /// 节点的已确认容器：快照里没被这次改动的笔记盖掉的，加上改动里的笔记写的。
    fn containers(&mut self, n: Id) -> Vec<Id> {
        if self.holders.is_none() {
            let ok = |r: &Relation| r.kind == RelationKind::Contains && r.status == RelationStatus::Confirmed && r.from != r.to;
            let mut m: HashMap<Id, Vec<Id>> = HashMap::new();
            for r in self.snap.relations.iter().filter(|r| ok(r) && !self.note_at.contains_key(&r.from)) {
                m.entry(r.to).or_default().push(r.from);
            }
            for (k, c) in self.changes.iter().enumerate() {
                if let Change::Note { after: Some(a), .. } = c
                    && self.note_at.get(&a.node.id) == Some(&k)
                {
                    a.relations.iter().filter(|r| ok(r)).for_each(|r| m.entry(r.to).or_default().push(r.from));
                }
            }
            self.holders = Some(m);
        }
        self.holders.as_ref().and_then(|m| m.get(&n)).cloned().unwrap_or_default()
    }

    fn base(&mut self) -> &Spaces {
        let (snap, g) = (self.snap, self.cfg.geometry());
        let before = &self.sizes.before;
        self.base.get_or_insert_with(|| Spaces::of_measured(snap, g, before))
    }

    /// 放卡时一样东西占多大：规划前就在的按整个库的几何（框是框、卡是量好的），这次新来的按写入后量的，量不了按槽估。
    fn size_of(&mut self, i: &Instance) -> [f64; 2] {
        let own = self.sizes.after.get(&i.id).copied().unwrap_or_else(|| kb_layout::space::footprint(i.size, self.cfg.slot));
        self.base().size_or(i.id, Some(own))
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
