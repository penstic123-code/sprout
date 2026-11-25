//! 嵌套空间（design/space-build.md「两层裁剪」）：快照 → 每个空间的子项、局部 R 树、框的几何、合并连线和纸形。
//! 只随（主题、快照）变，在后台线程上建（cull.rs 的 Job），界面线程每帧只读、只碰看得见的。
//! 框的几何是 kb-layout `space.rs` 的同一个函数（命令层放卡也调它），这里不另算一份。
//! 只是数据，不画东西（画在 board.rs、frame.rs）。

use std::collections::HashMap;

use kb_domain::{Id, RelationKind, Snapshot};
use kb_layout::space::{self as geo, DEPTH, Geometry};
use kb_theme::{EdgeStyle, Lod, NodeStyle, Theme};
use rstar::{AABB, RTree, primitives::{GeomWithData, Rectangle}};

use crate::{
    basis::Basis,
    components::{self, Component},
    looks::Looks,
    measure,
    tree::Role,
};

/// 设置里的 `[space]`（kb-command 的设置，打开知识库时由界面交给白板）：框的几何和每个子项默认画几条合并线。
#[derive(Clone, Copy, Debug)]
pub struct Config {
    pub geometry: Geometry,
    pub lines: usize,
}

/// 一个实例（和快照里的实例同序，节点不在快照里的跳过）。
pub struct Item {
    /// 在 `snap.instances` 里的下标。
    pub inst: usize,
    pub node: Id,
    /// 所在的空间（`spaces` 下标，0 是根空间）。
    pub space: usize,
    /// 在所在空间里占多大（有框是框，没有是自己的尺寸或一个槽）。
    pub size: [f64; 2],
    /// 有子项的实例是框：它里面那个空间的下标。
    pub frame: Option<usize>,
    /// 这张纸在卡片级的样子（`papers` 下标）：字太小时画的纸形、标签级的纸都取它。
    pub paper: u32,
    /// 远看时标题的样子：标签级的标题折出的每一行有多宽（世界单位），纸形上画成同样长的淡墨条。
    pub greek: Box<[f32]>,
    /// 这个子项是 a 端的真实线、合并线（所在空间 `lines` / `links` 的下标）：每帧只从画出来的子项找线，不扫整个空间。
    /// 只记 a 端：两头都画出来才画，从 a 端找到就不会重复。
    pub lines: Vec<u32>,
    pub links: Vec<u32>,
}

pub struct Space {
    /// 这个空间是哪个框（`items` 下标）；根空间是 None。
    pub owner: Option<usize>,
    /// 子项局部坐标里落在框中心的那一点。
    pub origin: [f64; 2],
    pub children: Vec<usize>,
    /// 里面有框：看不看得清按收起的卡上的名字（屏幕字号固定）判断，不按卡片标题。
    pub nested: bool,
    /// 子项里最矮的那个有多高（局部单位）：里面是框时，它在屏幕上写得下名字就展开。
    pub least: f64,
    /// 两头都是这个空间直接子项的关系：画真实的线。
    pub lines: Vec<Line>,
    /// 跨框的关系按（子项, 子项）合成的线。
    pub links: Vec<Link>,
    /// 框的色板名（分支色）。
    pub tint: Option<String>,
    /// 放在这个空间里的组件（种类和大小在这里查好，每帧只画看得见的空间里的）。
    pub components: Vec<Placed>,
    tree: RTree<GeomWithData<Rectangle<[f64; 2]>, usize>>,
}

/// 空间里的一个组件：快照里的 id 和 parent（取数据、换算位置用），种类和占多大（主题单位）。
pub struct Placed {
    pub id: Id,
    pub parent: Option<Id>,
    pub kind: &'static dyn Component,
    pub size: [f32; 2],
}

pub struct Line {
    /// 在 `snap.relations` 里的下标。
    pub rel: usize,
    pub a: usize,
    pub b: usize,
    pub style: EdgeStyle,
}

pub struct Link {
    pub a: usize,
    pub b: usize,
    /// 合进来的关系（`snap.relations` 下标）：条数就是它的长度；悬停时按它画真实的线。
    pub rels: Vec<usize>,
    /// 两头各自最粗的前几条之内（设置 `[space] lines`）：平时只画这些。
    pub top: bool,
}

pub struct Spaces {
    pub items: Vec<Item>,
    pub spaces: Vec<Space>,
    /// 实例 id → `items` 下标。
    pub at: HashMap<Id, usize>,
    /// 节点 → 它的第一个实例（连线端点、框都认它）。
    pub owner: HashMap<Id, usize>,
    /// 卡片级的目标样式（几十种）：纸的大小、纸色、纸边、贴面影、纸纹都从这里取，远近同一张纸。
    pub papers: Vec<NodeStyle>,
    /// 卡片级标题的字号（世界单位）：乘有效缩放就是屏幕上的字有多大，判断看不看得清。
    pub title: f32,
    /// 全局 [node.label] 合并出来的样式：远看的纸形按它的内边距、标题字画淡墨条（和 `Item::greek` 折行用的同一份）。
    pub label: NodeStyle,
    pub config: Config,
    layout: geo::Spaces,
}

impl Spaces {
    pub fn new(snap: &Snapshot, theme: &Theme, basis: &Basis, config: Config) -> Spaces {
        let g = config.geometry;
        let geo_items: Vec<geo::Item> = snap.instances.iter().map(|i| geo::Item { id: i.id, parent: i.parent, pos: i.pos, size: i.size }).collect();
        let layout = geo::Spaces::new(&geo_items, g);
        // 纸形按卡片级的目标样式（几十种组合，合并一次）；号就是样式缓存的号。
        // 远看的淡墨条按全局 [node.label] 的标题折行——和画的时候（board.rs far）用同一份。
        let mut looks = Looks::default();
        let label = theme.resolve(std::iter::once(theme.node.get(Lod::Label)));
        let mut papers = Vec::new();
        let (mut items, mut at, mut owner) = (Vec::with_capacity(snap.instances.len()), HashMap::new(), HashMap::new());
        for (i, inst) in snap.instances.iter().enumerate() {
            let Some(node) = snap.nodes.get(&inst.node) else { continue };
            let (style, _, n) = looks.get(theme, Lod::Card, basis, inst, node, [false; 3]);
            if n as usize == papers.len() {
                papers.push(style);
            }
            let t = &label.title;
            let room = style.size[0] - label.padding * 2.0;
            let greek = measure::wrap(&basis.contents[&node.id].title, t.size, room, t.max_lines.round() as usize).iter().map(|l| measure::width(l, t.size).min(room)).collect();
            at.insert(inst.id, items.len());
            owner.entry(node.id).or_insert(items.len());
            items.push(Item { inst: i, node: node.id, space: 0, size: layout.size_or(inst.id, inst.size), frame: None, paper: n, greek, lines: Vec::new(), links: Vec::new() });
        }
        drop(looks);
        // 空间：根，加每个有子项的实例一个。父级不在快照里的（坏数据）当根空间的。
        let mut spaces = vec![blank(None, [0.0; 2], None)];
        for k in 0..items.len() {
            let inst = &snap.instances[items[k].inst];
            if let Some(f) = layout.frame(inst.id) {
                items[k].frame = Some(spaces.len());
                spaces.push(blank(Some(k), f.origin, tint(theme, basis, snap, k, &items)));
            }
        }
        for k in 0..items.len() {
            let parent = snap.instances[items[k].inst].parent.and_then(|p| at.get(&p)).and_then(|&p| items[p].frame);
            items[k].space = parent.unwrap_or(0);
            spaces[items[k].space].children.push(k);
            let sp = &mut spaces[items[k].space];
            sp.nested |= items[k].frame.is_some();
            sp.least = sp.least.min(items[k].size[1]);
        }
        // 组件按 parent 归到空间（parent 不是框的看不见，不收）。
        for c in snap.components.values() {
            let Some(kind) = components::find(&c.kind) else { continue };
            let space = match c.parent {
                None => Some(0),
                Some(p) => at.get(&p).and_then(|&k| items[k].frame),
            };
            if let Some(space) = space {
                spaces[space].components.push(Placed { id: c.id, parent: c.parent, kind, size: kind.size(theme) });
            }
        }
        let mut s = Spaces { items, spaces, at, owner, papers, title: card_title(theme), label, config, layout };
        s.connect(snap, theme);
        for sp in &mut s.spaces {
            let rects = sp.children.iter().map(|&k| {
                let (p, z) = (snap.instances[s.items[k].inst].pos, s.items[k].size);
                GeomWithData::new(Rectangle::from_corners([p[0] - z[0] / 2.0, p[1] - z[1] / 2.0], [p[0] + z[0] / 2.0, p[1] + z[1] / 2.0]), k)
            });
            sp.tree = RTree::bulk_load(rects.collect());
        }
        s
    }

    /// 空间 `space` 里落在局部坐标框里的子项。
    pub fn within(&self, space: usize, lo: [f64; 2], hi: [f64; 2]) -> impl Iterator<Item = usize> + '_ {
        self.spaces[space].tree.locate_in_envelope_intersecting(AABB::from_corners(lo, hi)).map(|g| g.data)
    }

    /// 框 `space` 的局部点 → 它所在空间的坐标（`pos` 是框的实例在外面的位置）。
    pub fn up(&self, space: usize, pos: [f64; 2], p: [f64; 2]) -> [f64; 2] {
        let (o, k) = (self.spaces[space].origin, self.config.geometry.scale);
        [pos[0] + (p[0] - o[0]) * k, pos[1] + (p[1] - o[1]) * k]
    }

    /// 反过来：外面的点 → 框 `space` 的局部坐标。
    pub fn down(&self, space: usize, pos: [f64; 2], q: [f64; 2]) -> [f64; 2] {
        let (o, k) = (self.spaces[space].origin, self.config.geometry.scale);
        [o[0] + (q[0] - pos[0]) / k, o[1] + (q[1] - pos[1]) / k]
    }

    /// 空间的框实例 id（根空间是 None）。
    pub fn frame_id(&self, snap: &Snapshot, space: usize) -> Option<Id> {
        self.spaces[space].owner.map(|k| snap.instances[self.items[k].inst].id)
    }

    /// 实例 `item` 的中心在空间 `space` 的坐标里（聚焦、跟卡笔迹找屏外的卡用）。
    pub fn pos_in(&self, snap: &Snapshot, item: usize, space: usize) -> [f64; 2] {
        let inst = &snap.instances[self.items[item].inst];
        let from = (self.items[item].space != 0).then(|| self.frame_id(snap, self.items[item].space)).flatten();
        self.layout.convert(from, self.frame_id(snap, space), inst.pos)
    }

    /// 空间 `space` 里一个单位在根空间里多大（层层乘比例）：屏外的卡估矩形用。
    pub fn scale_of(&self, space: usize) -> f64 {
        let (mut k, mut s) = (1.0, space);
        for _ in 0..DEPTH {
            let Some(o) = self.spaces[s].owner else { break };
            k *= self.config.geometry.scale;
            s = self.items[o].space;
        }
        k
    }

    /// 合并连线和真实的线：每条关系两头取节点的第一个实例，往上找两边最近的共同空间；
    /// 两头都是那个空间的直接子项就是真实的线（两头都是框的除外，并进框间的合并线），否则在那里合成（子项, 子项）一条。一头是另一头的祖先（框和它里面的卡）不画：放进框就表示属于。
    fn connect(&mut self, snap: &Snapshot, theme: &Theme) {
        let chain = |mut x: usize| {
            let mut v = Vec::new();
            for _ in 0..DEPTH {
                let s = self.items[x].space;
                v.push((s, x));
                match self.spaces[s].owner {
                    Some(o) => x = o,
                    None => break,
                }
            }
            v
        };
        let mut merged: HashMap<(usize, usize, usize), Vec<usize>> = HashMap::new();
        let mut lines: Vec<(usize, Line)> = Vec::new();
        for (rel, r) in snap.relations.iter().enumerate().filter(|(_, r)| r.live()) {
            let sub = match &r.kind {
                RelationKind::Semantic(t) => Some(t.as_str()),
                _ => None,
            };
            let (Some(&a), Some(&b), Some(style)) = (self.owner.get(&r.from), self.owner.get(&r.to), theme.edge.styled(r.kind.theme_key(), sub, r.status.word())) else {
                continue;
            };
            let ca = chain(a);
            let Some((s, x, y)) = chain(b).into_iter().find_map(|(s, y)| ca.iter().find(|(t, _)| *t == s).map(|&(_, x)| (s, x, y))) else { continue };
            if x == y {
                continue;
            }
            // 两头都是框：框间的直接关系和里面卡的关系并进同一条合并线（条数加一），不再另画一条真实的线。
            if x == a && y == b && !(self.items[a].frame.is_some() && self.items[b].frame.is_some()) {
                lines.push((s, Line { rel, a, b, style }));
            } else {
                merged.entry((s, x.min(y), x.max(y))).or_default().push(rel);
            }
        }
        for (s, l) in lines {
            self.items[l.a].lines.push(self.spaces[s].lines.len() as u32);
            self.spaces[s].lines.push(l);
        }
        let mut by_space: Vec<Vec<Link>> = (0..self.spaces.len()).map(|_| Vec::new()).collect();
        for ((s, a, b), rels) in merged {
            by_space[s].push(Link { a, b, rels, top: false });
        }
        let n = self.config.lines;
        for (s, mut links) in by_space.into_iter().enumerate() {
            // 顺序固定（HashMap 每次不同）：粗的先，同样粗按两头的下标。
            links.sort_by(|x, y| y.rels.len().cmp(&x.rels.len()).then((x.a, x.b).cmp(&(y.a, y.b))));
            let mut used: HashMap<usize, usize> = HashMap::new();
            for l in &mut links {
                let (ua, ub) = (used.get(&l.a).copied().unwrap_or(0), used.get(&l.b).copied().unwrap_or(0));
                // 每个子项只留最粗的前 n 条：两头都还有名额才画，画了才占名额。
                l.top = ua < n && ub < n;
                if l.top {
                    *used.entry(l.a).or_default() += 1;
                    *used.entry(l.b).or_default() += 1;
                }
            }
            for (i, l) in links.iter().enumerate() {
                self.items[l.a].links.push(i as u32);
            }
            self.spaces[s].links = links;
        }
    }
}

fn blank(owner: Option<usize>, origin: [f64; 2], tint: Option<String>) -> Space {
    Space { owner, origin, children: Vec::new(), nested: false, least: f64::INFINITY, lines: Vec::new(), links: Vec::new(), tint, components: Vec::new(), tree: RTree::new() }
}

/// 框的色板：分支跟它在主题 [tree] tints 里轮到的那种，根空间的框用所在区域的。
fn tint(theme: &Theme, basis: &Basis, snap: &Snapshot, k: usize, items: &[Item]) -> Option<String> {
    let tints = &theme.tree.tints;
    let branch = match basis.tree.role.get(&items[k].node) {
        Some(Role::Branch(b) | Role::Leaf(b)) if !tints.is_empty() => Some(tints[b % tints.len()].clone()),
        _ => None,
    };
    branch.or_else(|| basis.patches.get(&snap.instances[items[k].inst].region).and_then(Option::as_ref).and_then(|p| p.tint.clone()))
}

/// 卡片级标题的字号：全局 [node.card] 合并出来的。
fn card_title(theme: &Theme) -> f32 {
    theme.resolve(std::iter::once(theme.node.get(Lod::Card))).title.size
}

/// 展开（或正在展开 / 收起）的框：`item` 是它在 `Spaces::items` 里的下标，`space` 是它里面那个空间，
/// `at` 是它在当前空间的中心（拖动预览时和快照不同），`p` 是展开进度 0–1。
#[derive(Clone, Copy, PartialEq)]
pub struct Open {
    pub item: usize,
    pub frame: Id,
    pub space: usize,
    pub at: [f64; 2],
    pub p: f32,
}

/// 这一帧看得见的空间：当前空间和展开的框（两层）。笔迹、组件按自己的 `parent` 查这里：
/// 看得见的就换算到当前空间，别处的不画。
pub struct Shown<'a> {
    sp: &'a Spaces,
    cur: usize,
    cur_id: Option<Id>,
    open: Vec<Open>,
}

/// 缓存键：当前空间的框，加每个展开的框。位置和进度不在键里：拖框、展开动画只是换算变了（`Place::affine`），缓存不用重建。
pub type ShownKey = (Option<Id>, Vec<Id>);

/// 一个看得见的空间到当前空间的换算。
pub struct Place<'a> {
    sp: &'a Spaces,
    open: Option<&'a Open>,
}

impl<'a> Shown<'a> {
    pub fn new(sp: &'a Spaces, cur: usize, cur_id: Option<Id>, open: Vec<Open>) -> Shown<'a> {
        Shown { sp, cur, cur_id, open }
    }

    /// 用完把展开表还回去，下一帧接着用，不重新分配。
    pub fn release(self) -> Vec<Open> {
        let mut o = self.open;
        o.clear();
        o
    }

    /// 当前空间和展开的框里的空间（`Spaces::spaces` 下标）。
    pub fn spaces(&self) -> impl Iterator<Item = usize> + '_ {
        std::iter::once(self.cur).chain(self.open.iter().map(|o| o.space))
    }

    /// 当前空间的框（根空间是 None）。
    pub fn cur_id(&self) -> Option<Id> {
        self.cur_id
    }

    /// 展开的框（实例 id）。
    pub fn open_frames(&self) -> impl Iterator<Item = Id> + '_ {
        self.open.iter().map(|o| o.frame)
    }

    /// `parent` 空间这一帧看不看得见；看得见就给它到当前空间的换算。
    pub fn place(&self, parent: Option<Id>) -> Option<Place<'_>> {
        if parent == self.cur_id {
            return Some(Place { sp: self.sp, open: None });
        }
        self.open.iter().find(|o| Some(o.frame) == parent).map(|o| Place { sp: self.sp, open: Some(o) })
    }

    pub fn key(&self) -> ShownKey {
        (self.cur_id, self.open.iter().map(|o| o.frame).collect())
    }

    pub fn is(&self, k: &ShownKey) -> bool {
        k.0 == self.cur_id && k.1.len() == self.open.len() && k.1.iter().zip(&self.open).all(|(a, o)| *a == o.frame)
    }
}

impl Place<'_> {
    /// 这个空间里的点 → 当前空间的坐标。展开的框和卡同一个算法：从框中心按进度散开。
    pub fn map(&self, q: [f64; 2]) -> [f64; 2] {
        let Some(o) = self.open else { return q };
        let u = self.sp.up(o.space, o.at, q);
        [o.at[0] + (u[0] - o.at[0]) * o.p as f64, o.at[1] + (u[1] - o.at[1]) * o.p as f64]
    }

    /// `map` 是平移加等比缩放：q → q·s + t，返回 (s, t)。从 `map` 本身取两点得出，不另写一份换算公式。
    pub fn affine(&self) -> (f64, [f64; 2]) {
        let t = self.map([0.0, 0.0]);
        (self.map([1.0, 0.0])[0] - t[0], t)
    }

    /// 这个空间里一个单位在当前空间里多大。
    pub fn scale(&self) -> f64 {
        if self.open.is_some() { self.sp.config.geometry.scale } else { 1.0 }
    }

    /// 框在展开 / 收起时跟着淡入淡出。
    pub fn alpha(&self) -> f32 {
        self.open.map_or(1.0, |o| o.p)
    }
}
