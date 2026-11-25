//! 聚焦（roadmap P6 包 ⑤）：选中一张卡按聚焦，相关的卡（一层或两层，可按关系类型筛选）临时排到它周围，
//! 其余淡出、连线只画这一圈。临时位置只在这里（内存），从不写库；退出就回到快照里的位置。
//! 聚焦中点另一张卡接着聚焦，压一层栈，"返回"弹回上一层。摆法交给 kb-layout 的 radial 布局。
//! 找一圈要扫全部关系，在后台线程上排（background.rs）；排好之前照旧显示上一圈，界面每帧 `poll` 取结果。
//! 临时位置是白板当前空间的坐标（design/space-build.md「两层裁剪」）：这一圈不管收在哪一层，都换算到当前空间里排、在那里画。

use std::{
    collections::{BTreeSet, HashMap, HashSet},
    sync::Arc,
};

use kb_domain::{Id, Instance, RelationKind, Snapshot};
use kb_scene::ui::Focus;
use kb_theme::{Edges, Theme};

use crate::background::Latest;

/// 关系筛选：菜单上的字和主题里的关系名（None = 全部）。
pub const FILTERS: [(&str, Option<&str>); 5] =
    [("全部", None), ("引用", Some("reference")), ("语义", Some("semantic")), ("包含", Some("contains")), ("空间", Some("spatial_parent"))];

#[derive(Default)]
pub struct Spotlight {
    /// 聚焦过的中心实例，最后一个是当前。
    stack: Vec<Id>,
    /// 展开几层（1 或 2）。
    pub depth: usize,
    /// FILTERS 的下标。
    pub filter: usize,
    temp: Focus,
    /// 后台排的结果（给哪个中心排的、排好的一圈）；None = 中心的实例没了，退出聚焦。
    work: Latest<(Id, Option<Focus>)>,
    /// 交了还没取回的排布数（界面据此继续画，结果到了那帧换上）。
    waiting: usize,
    /// 白板的当前空间（框的实例 id；None = 根空间）：临时位置按它的坐标排。
    pub here: Option<Id>,
    /// 设置 `[space]`（框的几何，换算坐标用）；没给就用默认设置。
    pub space: Option<kb_scene::space::Config>,
}

impl Spotlight {
    pub fn active(&self) -> bool {
        !self.stack.is_empty()
    }

    pub fn center(&self) -> Option<Id> {
        self.stack.last().copied()
    }

    /// 第一圈排好之前不算聚焦（不然一帧里全部淡出）。
    pub fn view(&self) -> Option<&Focus> {
        (self.active() && !self.temp.at.is_empty()).then_some(&self.temp)
    }

    /// 取后台排好的一圈。
    pub fn poll(&mut self) {
        if let Some(done) = self.work.take() {
            self.waiting = 0;
            // 中心已经换了的（排的途中又点了别的、或退出了）不要。
            let (center, focus) = Arc::unwrap_or_clone(done);
            if self.center() == Some(center) {
                match focus {
                    Some(f) => self.temp = f,
                    None => self.exit(),
                }
            }
        }
    }

    /// 后台还在排。
    pub fn busy(&self) -> bool {
        self.waiting > 0
    }

    /// 等后台排完（基准量改前的做法用）。
    pub fn wait(&mut self) {
        while self.view().is_none() && self.active() {
            std::thread::yield_now();
            self.poll();
        }
    }

    /// 聚焦到一张卡（聚焦中再点一张就压一层）。
    pub fn enter(&mut self, inst: Id, snap: &Arc<Snapshot>, theme: &Theme) {
        if self.center() != Some(inst) {
            self.stack.push(inst);
        }
        self.depth = self.depth.clamp(1, 2);
        self.refresh(snap, theme);
    }

    /// 返回上一层；栈空了就是退出聚焦。
    pub fn back(&mut self, snap: &Arc<Snapshot>, theme: &Theme) {
        self.stack.pop();
        self.refresh(snap, theme);
    }

    pub fn exit(&mut self) {
        self.stack.clear();
        self.temp = Focus::default();
    }

    /// 按当前中心、层数、筛选重新排（层数、筛选变了，或者快照换了）。中心的实例没了就退出。
    pub fn refresh(&mut self, snap: &Arc<Snapshot>, theme: &Theme) {
        let Some(center) = self.center() else { return self.exit() };
        let (snap, edge, spacing, depth, filter) = (snap.clone(), theme.edge.clone(), theme.layout.spacing, self.depth, FILTERS[self.filter].1);
        let (here, geometry) = (self.here, self.space.unwrap_or_else(|| crate::vault::space(None)).geometry);
        self.waiting += 1;
        self.work.submit(move || {
            let c = snap.instances.iter().find(|i| i.id == center);
            (center, c.map(|c| arrange(c, &snap, &edge, spacing, depth, filter, here, geometry)))
        });
    }
}

/// 从中心节点沿关系走 depth 层，每个节点取一个实例（优先和中心同一个区域的），位置换算到当前空间 here，交给 radial 布局排开。
#[allow(clippy::too_many_arguments)]
fn arrange(center: &Instance, snap: &Snapshot, edge: &Edges, spacing: f64, depth: usize, filter: Option<&str>, here: Option<Id>, geometry: kb_layout::space::Geometry) -> Focus {
    let rels: Vec<_> = snap.relations.iter().filter(|r| r.live() && filter.is_none_or(|f| r.kind.theme_key() == f)).collect();
    let mut reached: HashSet<Id> = [center.node].into();
    let mut ring: HashSet<Id> = [center.node].into();
    for _ in 0..depth {
        let next: Vec<Id> = rels
            .iter()
            .flat_map(|r| [(r.from, r.to), (r.to, r.from)])
            .filter(|(a, b)| ring.contains(a) && !reached.contains(b))
            .map(|(_, b)| b)
            .collect();
        ring = next.into_iter().filter(|b| reached.insert(*b)).collect();
    }
    let mut inst_of: HashMap<Id, &Instance> = HashMap::new();
    for i in snap.instances.iter().filter(|i| reached.contains(&i.node)) {
        let e = inst_of.entry(i.node).or_insert(i);
        if e.region != center.region && i.region == center.region {
            *e = i;
        }
    }
    inst_of.insert(center.node, center);
    // 方向组：每种关系（语义关系按类型）一组，按名字排好编号，同样的数据永远同样的方向。
    let lane_name = |k: &RelationKind| match k {
        RelationKind::Semantic(t) => t.clone(),
        other => other.theme_key().to_string(),
    };
    let names: BTreeSet<String> = rels.iter().map(|r| lane_name(&r.kind)).collect();
    let lane: HashMap<&String, u32> = names.iter().zip(0..).collect();
    let edges = rels
        .iter()
        .filter_map(|r| {
            let (a, b) = (inst_of.get(&r.from)?, inst_of.get(&r.to)?);
            let sub = match &r.kind {
                RelationKind::Semantic(t) => Some(t.as_str()),
                _ => None,
            };
            let weight = edge.style(r.kind.theme_key(), sub).map_or(1.0, |s| s.weight as f64);
            Some(kb_layout::Edge { a: a.id, b: b.id, weight, lane: lane[&lane_name(&r.kind)] })
        })
        .collect();
    let items: Vec<kb_layout::space::Item> = snap.instances.iter().map(|i| kb_layout::space::Item { id: i.id, parent: i.parent, pos: i.pos, size: i.size }).collect();
    let spaces = kb_layout::space::Spaces::new(&items, geometry);
    let pos = |i: &Instance| spaces.convert(i.parent, here, i.pos);
    let nodes = inst_of.values().map(|i| kb_layout::Node { id: i.id, pos: pos(i), pinned: i.id == center.id }).collect();
    let input = kb_layout::Input { nodes, edges, spacing };
    let radial = kb_layout::get("radial").expect("radial 布局已注册");
    let mut at: HashMap<Id, [f64; 2]> = radial.run(&input).into_iter().collect();
    at.insert(center.id, pos(center));
    Focus { at }
}
