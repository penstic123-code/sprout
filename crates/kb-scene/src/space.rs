//! 嵌套空间（design/space-build.md、design/recursive-expand.md）：快照 → 每个空间的子项、局部 R 树、框的几何、合并连线和纸形。
//! 只随（主题、快照）变，在后台线程上建（cull.rs 的 Job），界面线程每帧只读、只碰看得见的。
//! 框的几何是 kb-layout `space.rs` 的同一个函数（命令层放卡也调它），这里不另算一份。
//! 只是数据，不画东西（画在 board.rs、frame.rs）。

use std::{collections::HashMap, sync::Arc};

use kb_domain::{Id, Relation, RelationKind, Snapshot};
use kb_layout::space::{self as geo, Geometry};
use kb_theme::{EdgeStyle, Lod, NodeStyle, Theme};
use rstar::{AABB, RTree, primitives::{GeomWithData, Rectangle}};

use crate::{
    basis::Basis,
    channel,
    fit,
    glance,
    components::{self, Component},
    draw::{Point, Rect},
    lod,
    looks::Looks,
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
    /// 这张纸在卡片级的样子（`papers` 下标）：远看的纸、标签级的纸都取它。
    pub paper: u32,
}

pub struct Space {
    /// 这个空间是哪个框（`items` 下标）；根空间是 None。
    pub owner: Option<usize>,
    /// 子项局部坐标里落在框中心的那一点。
    pub origin: [f64; 2],
    pub children: Vec<usize>,
    /// 放在这个空间里的笔迹（快照 `strokes` 的 id）：笔迹层只给看得见的空间建组，不每次扫全部笔迹。
    pub strokes: Vec<Id>,
    /// 两头都是这个空间直接子项的关系：画真实的线。
    pub lines: Vec<Line>,
    /// 跨框的关系按（子项, 子项）合成的线。
    pub links: Vec<Link>,
    /// 祖先框与其内部后代卡片/子框之间的显式语义关系（(祖先框 item 下标, snap.relations 下标)）：框展开时由 lift.rs 拆出真实连线。
    pub self_links: Vec<(usize, usize)>,
    /// 框的色板名（分支色）。
    pub tint: Option<String>,
    /// 框里的卡远看整句标题能写多大：缩放 1 时的中位数（这一层的局部单位；子框代进它自己的，见 `titles`）。
    /// 乘这一层的有效缩放就是框里多半的卡标题在屏上多大，小于 [lod] read（写不全了）这个框收成一块（walk.rs）。没有卡是无穷大（不按标题收）。
    pub title: f64,
    /// 同层收起子框的代表短边（25 分位，下限不低于默认卡高）：极远缩放时用来让同层全部白板封面标题同步淡出，不出现一半有一半没。
    pub frame_short: f64,
    /// 放在这个空间里的组件（数据在这里解析好、大小查好，每帧只画看得见的空间里的）。
    pub components: Vec<Placed>,
    tree: RTree<GeomWithData<Rectangle<[f64; 2]>, usize>>,
}

/// 空间里的一个组件：快照里的 id 和 parent（取位置、换算用），解析好的组件（关系白板连布局一起算好）和占多大（主题单位）。
pub struct Placed {
    pub id: Id,
    pub parent: Option<Id>,
    pub comp: Arc<dyn Component>,
    pub size: [f32; 2],
}

pub struct Line {
    /// 在 `snap.relations` 里的下标。
    pub rel: usize,
    pub a: usize,
    pub b: usize,
    pub style: EdgeStyle,
    /// 两头的卡都已确认（`sure`）：连线预算按它排先后，在后台随快照算好，画的那一帧不逐条查节点表。
    pub sure: bool,
    /// 绕开同空间别的纸的直角折线（局部坐标，`channel::route`，并排挪过）；两头叠着画不出来是空的。
    pub route: Arc<[Point]>,
}

/// 关系两头的卡都已确认（连线预算排先后用，budget.rs）。
pub fn sure(snap: &Snapshot, r: &Relation) -> bool {
    let ok = |id: &Id| snap.nodes.get(id).is_some_and(|n| n.status == kb_domain::Status::Confirmed);
    ok(&r.from) && ok(&r.to)
}

pub struct Link {
    pub a: usize,
    pub b: usize,
    /// 合进来的关系（`snap.relations` 下标）：条数就是它的长度；悬停时按它画真实的线。
    pub rels: Vec<usize>,
    /// 绕开同空间别的纸的直角折线（局部坐标，同 `Line::route`）。
    pub route: Arc<[Point]>,
}

pub struct SpaceView {
    pub items: Vec<Item>,
    /// 快照中的实例已经按 (z, id) 排好时，帧内可以直接按下标比较。
    pub(crate) layer_ordered: bool,
    pub spaces: Vec<Space>,
    /// 实例 id → `items` 下标。
    pub at: HashMap<Id, usize>,
    /// 节点 → 它的第一个实例（连线端点、框都认它）。
    pub owner: HashMap<Id, usize>,
    /// `(node_id, item_idx)` 按节点 id 排好序：查找一个节点的全部实例走二分，O(log N) 不扫全表。
    by_node: Vec<(Id, usize)>,
    /// 卡片级的目标样式（几十种）：纸的大小、纸色、纸边、贴面影、纸纹都从这里取，远近同一张纸。
    pub papers: Vec<NodeStyle>,
    /// 卡片级正文的字号（世界单位）：乘有效缩放就是正文在屏上多大，远看三档按它切（[lod] middle / map）。
    pub body: f32,
    pub config: Config,
    layout: geo::Spaces,
}

impl SpaceView {
    pub fn new(snap: &Snapshot, theme: &Theme, basis: &Basis, config: Config) -> SpaceView {
        let g = config.geometry;
        // 纸形按卡片级的目标样式（几十种组合，合并一次）；号就是样式缓存的号。
        // 卡多高（fit.rs）在这里量一次、填进框的几何：画、点中、选中框、框的外框从此都是这一个尺寸。框（有子项、子白板）的大小归几何算。
        let mut looks = Looks::default();
        let mut papers = Vec::new();
        let mut cards = HashMap::with_capacity(snap.instances.len());
        let (mut items, mut at, mut owner) = (Vec::with_capacity(snap.instances.len()), HashMap::new(), HashMap::new());
        for (i, inst) in snap.instances.iter().enumerate() {
            let Some(node) = snap.nodes.get(&inst.node) else { continue };
            let (style, skin, n) = looks.get(theme, Lod::Card, basis, inst, node, [false; 3]);
            if !kb_domain::board::is_board(node) {
                cards.insert(inst.id, fit::size(theme, &style, skin, &basis.contents[&node.id], &node.kind, inst.size));
            }
            if n as usize == papers.len() {
                papers.push(style);
            }
            at.insert(inst.id, items.len());
            owner.entry(node.id).or_insert(items.len());
            items.push(Item { inst: i, node: node.id, space: 0, size: [0.0; 2], frame: None, paper: n });
        }
        drop(looks);
        let layout = geo::Spaces::of_measured(snap, g, &cards);
        for it in &mut items {
            it.size = layout.size(snap.instances[it.inst].id);
        }
        // 空间：根，加每个有子项的实例一个。父级不在快照里的（坏数据）当根空间的。
        let mut spaces = vec![blank(None, [0.0; 2], None)];
        for k in 0..items.len() {
            let inst = &snap.instances[items[k].inst];
            if let Some(f) = layout.frame(inst.id) {
                items[k].frame = Some(spaces.len());
                spaces.push(blank(Some(k), f.origin, tint(basis, snap, k, &items)));
            }
        }
        for k in 0..items.len() {
            let parent = snap.instances[items[k].inst].parent.and_then(|p| at.get(&p)).and_then(|&p| items[p].frame);
            items[k].space = parent.unwrap_or(0);
            // 根空间只收在地图上的（kb-domain board.rs `on_map`：演示板、架子上的不收）；它们自己的空间照建，相机单独打开（kb-app camera.rs `sheet`）。
            if items[k].space == 0 && !kb_domain::board::on_map(snap, &snap.instances[items[k].inst]) {
                continue;
            }
            spaces[items[k].space].children.push(k);
        }
        // 自建页面上的组件、笔迹不画进白板（design/views.md「页面」）：按区域的 page 标记滤掉，只这一处。
        let on_page = |region: &Id| snap.regions.get(region).is_some_and(|r| r.page.is_some());
        // 笔迹同组件：按 parent 归到空间（parent 不是框的看不见，不收）。编辑页上的笔迹（带 page 挂点）只画在编辑页。
        for st in snap.strokes.values().filter(|s| !on_page(&s.region) && s.page.is_none()) {
            let space = match st.parent {
                None => Some(0),
                Some(p) => at.get(&p).and_then(|&k| items[k].frame),
            };
            if let Some(space) = space {
                spaces[space].strokes.push(st.id);
            }
        }
        // 组件按 parent 归到空间（parent 不是框的看不见，不收）。数据只在这里（后台重建时）解析一次。
        for c in snap.components.values().filter(|c| !on_page(&c.region)) {
            let Some(comp) = components::parse(&c.kind, &c.data) else { continue };
            let space = match c.parent {
                None => Some(0),
                Some(p) => at.get(&p).and_then(|&k| items[k].frame),
            };
            if let Some(space) = space {
                // 组件自己存了大小就用存的，否则按数据取主题里的默认大小。
                let size = c.size.map_or_else(|| comp.size(theme), |s| s.map(|v| v as f32));
                spaces[space].components.push(Placed { id: c.id, parent: c.parent, comp, size });
            }
        }
        let mut by_node: Vec<(Id, usize)> = items.iter().enumerate().map(|(k, it)| (it.node, k)).collect();
        by_node.sort_unstable_by_key(|&(id, k)| (id, k));
        let layer = |item: &Item| snap.instances[item.inst].layer();
        let layer_ordered = items.is_sorted_by(|a, b| !kb_domain::layer_cmp(layer(a), layer(b)).is_gt());
        let mut s = SpaceView { items, layer_ordered, spaces, at, owner, by_node, papers, body: card_body(theme), config, layout };
        let mut memo = vec![None; s.spaces.len()];
        let min_short = f64::from(theme.resolve(std::iter::once(theme.node.get(Lod::Card))).size[1]);
        for i in 0..s.spaces.len() {
            s.spaces[i].title = s.titles(snap, theme, basis, i, &mut memo);
            let mut shorts: Vec<f64> = s.spaces[i]
                .children
                .iter()
                .filter_map(|&k| s.items[k].frame.map(|_| s.items[k].size[0].min(s.items[k].size[1]).max(min_short)))
                .collect();
            if !shorts.is_empty() {
                let q = shorts.len() / 4;
                s.spaces[i].frame_short = *shorts.select_nth_unstable_by(q, f64::total_cmp).1;
            }
        }
        // 先建 R 树：connect 算绕开点要查同空间的纸。
        for sp in &mut s.spaces {
            let rects = sp.children.iter().map(|&k| {
                let r = rect(snap, &s.items[k]);
                GeomWithData::new(Rectangle::from_corners([r[0], r[1]], [r[2], r[3]]), k)
            });
            sp.tree = RTree::bulk_load(rects.collect());
        }
        s.connect(snap, theme);
        s
    }

    /// 空间 `i` 的 `title`（缩放 1 时，这一层的局部单位）：里面各样东西"远看标题写多大"的中位数，walk.rs 拿它判这个框读不读得出
    /// （design/map.md「唯一的判断」）。卡：它远看时标题的字号。子框：它收起后封面上标题的字号（同一个版面，`cover_title`），
    /// 且至少是它自己 `title` 的 2 倍——子框先收成封面，外面这个框更晚才收。
    /// memo 记算过的（Some），正在算的先记无穷大，坏数据里的环不会无限递归。
    fn titles(&self, snap: &Snapshot, theme: &Theme, basis: &Basis, i: usize, memo: &mut [Option<f64>]) -> f64 {
        if let Some(t) = memo[i] {
            return t;
        }
        memo[i] = Some(f64::INFINITY);
        let mut t: Vec<f64> = Vec::new();
        for &k in &self.spaces[i].children {
            let paper = &self.papers[self.items[k].paper as usize];
            match self.items[k].frame {
                Some(f) => {
                    let sub = self.titles(snap, theme, basis, f, memo) * self.config.geometry.scale;
                    t.push(self.cover_title(snap, theme, basis, k, f).map_or(sub * 2.0, |c| c.max(sub * 2.0)));
                }
                // 卡：远看标题的字号（lod.rs `title_size`），同远看卡上真写的（glance.rs）。没纸、没字的不算。
                None if paper.fill.0[3] > 0.0 => {
                    let text = basis.contents.get(&self.items[k].node).map_or("", |c| c.far_title());
                    if !text.is_empty() {
                        let room = lod::title_room(self.sheet(snap, k).map(|v| v as f32), &theme.lod);
                        t.push(lod::title_size(text, &paper.title, room, 0.0, lod::title_cap(paper.body.size, &theme.lod)) as f64);
                    }
                }
                None => {}
            }
        }
        t.retain(|v| v.is_finite());
        let v = if t.is_empty() {
            f64::INFINITY
        } else {
            let mid = t.len() / 2;
            *t.select_nth_unstable_by(mid, f64::total_cmp).1
        };
        memo[i] = Some(v);
        v
    }

    /// 框 `k`（里面是空间 `inner`）收起时封面上标题的字号（它所在那一层的局部单位），和 frame.rs `index_card` 画的同一个版面：
    /// 一张放大的卡（`glance::cover_unit`），有封面图时标题写在图下面那一截。没名字是 None。
    fn cover_title(&self, snap: &Snapshot, theme: &Theme, basis: &Basis, k: usize, inner: usize) -> Option<f64> {
        let item = &self.items[k];
        let name = snap.nodes.get(&item.node).map_or("", |n| n.title.as_str());
        if name.is_empty() {
            return None;
        }
        let paper = &self.papers[item.paper as usize];
        let size = item.size.map(|v| v as f32);
        let unit = glance::cover_unit(size, paper.size);
        let instance = snap.instances[item.inst].id;
        let mode = basis.patches.get(&instance).and_then(|p| p.as_ref()?.cover.as_deref());
        // 图解不解得开这里不知道（运行时才报）：按解得开算。
        let image = match mode {
            Some("mark" | "line" | "text") => false,
            Some(_) => true,
            None => self.has_image(basis, inner, 0),
        };
        let top = if image { theme.frame.cover.top } else { 0.0 };
        let room = lod::title_room([size[0] / unit, size[1] / unit * (1.0 - top)], &theme.lod);
        Some(f64::from(lod::title_size(name, &paper.title, room, 0.0, lod::title_cap(paper.body.size, &theme.lod)) * unit))
    }

    fn has_image(&self, basis: &Basis, space: usize, depth: usize) -> bool {
        depth <= 8
            && self.spaces[space].children.iter().any(|&c| {
                basis.contents.get(&self.items[c].node).is_some_and(|ct| ct.image_src.is_some())
                    || self.items[c].frame.is_some_and(|f| self.has_image(basis, f, depth + 1))
            })
    }

    /// 卡 `k` 的纸在它那一层多大（局部单位）：卡是量好的尺寸（fit.rs，同 `Item::size`）；框是实例写的框身，没写是卡片级皮肤的纸。
    /// 远看的纸、框里标题读不读得出都按它。
    pub fn sheet(&self, snap: &Snapshot, k: usize) -> [f64; 2] {
        let item = &self.items[k];
        if item.frame.is_none() {
            return item.size;
        }
        let paper = &self.papers[item.paper as usize];
        snap.instances[item.inst].size.unwrap_or(paper.size.map(|v| (v * paper.scale) as f64))
    }

    /// 空间 `space` 里落在局部坐标框里的子项。
    pub fn within(&self, space: usize, lo: [f64; 2], hi: [f64; 2]) -> impl Iterator<Item = usize> + '_ {
        self.spaces[space].tree.locate_in_envelope_intersecting(AABB::from_corners(lo, hi)).map(|g| g.data)
    }

    /// 每帧用现有的数组接收同一个区域查询的结果，R 树用栈遍历，免去迭代器内部的分配。
    pub(crate) fn collect_within(&self, space: usize, lo: [f64; 2], hi: [f64; 2], out: &mut Vec<usize>) {
        let _ = self.spaces[space].tree.locate_in_envelope_intersecting_int(AABB::from_corners(lo, hi), |g| {
            out.push(g.data);
            std::ops::ControlFlow::<()>::Continue(())
        });
    }

    /// 框 `space` 的局部点 → 它所在空间的坐标（`pos` 是框的实例在外面的位置）。
    pub fn up(&self, space: usize, pos: [f64; 2], p: [f64; 2]) -> [f64; 2] {
        geo::up(self.spaces[space].origin, pos, self.config.geometry.scale, p)
    }

    /// 反过来：外面的点 → 框 `space` 的局部坐标。
    pub fn down(&self, space: usize, pos: [f64; 2], q: [f64; 2]) -> [f64; 2] {
        geo::down(self.spaces[space].origin, pos, self.config.geometry.scale, q)
    }

    /// 子项 `k` 自己和往外一层层套着它的框（`items` 下标，从里往外，到根空间的子项为止）。
    /// 找"往上第一个画出来的"、算深度、算比例都从这里走（kb-layout `chain`，带环的保护）。
    pub fn ancestors(&self, k: usize) -> impl Iterator<Item = usize> + '_ {
        geo::chain(Some(k), |x| self.spaces[self.items[x].space].owner)
    }

    /// 空间的框实例 id（根空间是 None）。
    pub fn frame_id(&self, snap: &Snapshot, space: usize) -> Option<Id> {
        self.spaces[space].owner.map(|k| snap.instances[self.items[k].inst].id)
    }

    /// 框的最小尺寸（刚好包住里面子项的外接框，局部单位）；不是框是 None。
    /// 量好的空间几何（卡按量好的尺寸）：界面要按白板的同一份问"挤不挤"（kb-command spot.rs `crowded`）。
    pub fn layout(&self) -> &geo::Spaces {
        &self.layout
    }

    /// 节点 `node` 在快照里的全部已建项下标（二分按节点定位，保持快照顺序）。
    pub fn node_items(&self, node: Id) -> impl Iterator<Item = usize> + '_ {
        let start = self.by_node.partition_point(|&(id, _)| id < node);
        self.by_node[start..].iter().take_while(move |&&(id, _)| id == node).map(|&(_, k)| k)
    }

    pub fn min_size(&self, id: Id) -> Option<[f64; 2]> {
        self.layout.frame(id).map(|f| f.min_size)
    }

    /// 实例 `item` 的中心在空间 `space` 的坐标里（聚焦、跟卡笔迹找屏外的卡用）。
    pub fn pos_in(&self, snap: &Snapshot, item: usize, space: usize) -> [f64; 2] {
        let inst = &snap.instances[self.items[item].inst];
        let from = (self.items[item].space != 0).then(|| self.frame_id(snap, self.items[item].space)).flatten();
        self.layout.convert(from, self.frame_id(snap, space), inst.pos)
    }

    /// 空间 `from` 里的局部坐标 → 空间 `to` 的局部坐标（复用后台已算好的嵌套空间布局，不在界面线程重建 `Spaces`）。
    pub fn convert(&self, from: Option<Id>, to: Option<Id>, p: [f64; 2]) -> [f64; 2] {
        self.layout.convert(from, to, p)
    }

    /// 空间 `space` 里一个单位在根空间里多大（层层乘比例）：屏外的卡估矩形用。
    pub fn scale_of(&self, space: usize) -> f64 {
        let k = self.config.geometry.scale;
        self.spaces[space].owner.map_or(1.0, |o| self.ancestors(o).fold(1.0, |s, _| s * k))
    }

    /// 合并连线和真实的线：每条关系两头取节点的第一个实例，往上找两边最近的共同空间；
    /// 两头都是那个空间的直接子项就是真实的线（两头都是框的除外：都收起时并进框间的合并线，一头展开时 lift.rs 把它拆回真实的线），
    /// 否则在那里合成（子项, 子项）一条。一头是另一头的祖先（框和它里面的卡）不画：放进框就表示属于。
    /// 每条合并线和真实的线顺便算好绕开别的纸的直角走法（`route`）：只随快照变，界面每帧零开销。
    /// 每个子项画最粗的前几条（`[space] lines`）不在这里排：展开集合一变代表就变，在 lift.rs 排。
    fn connect(&mut self, snap: &Snapshot, theme: &Theme) {
        let chain = |x: usize| self.ancestors(x).map(|x| (self.items[x].space, x)).collect::<Vec<_>>();
        let mut merged: HashMap<(usize, usize, usize), Vec<usize>> = HashMap::new();
        let mut lines: Vec<(usize, Line)> = Vec::new();
        let mut self_links: Vec<(usize, usize, usize)> = Vec::new();
        for (rel, r) in snap.relations.iter().enumerate().filter(|(_, r)| r.live()) {
            let (Some(&a), Some(&b), Some(style)) = (self.owner.get(&r.from), self.owner.get(&r.to), style_of(theme, r)) else {
                continue;
            };
            let ca = chain(a);
            let Some((s, x, y)) = chain(b).into_iter().find_map(|(s, y)| ca.iter().find(|(t, _)| *t == s).map(|&(_, x)| (s, x, y))) else { continue };
            if x == y {
                if a != b && matches!(r.kind, RelationKind::Semantic(_)) {
                    self_links.push((s, x, rel));
                }
                continue;
            }
            if x == a && y == b {
                lines.push((s, Line { rel, a, b, style, sure: sure(snap, r), route: Arc::from([]) }));
            } else {
                merged.entry((s, x.min(y), x.max(y))).or_default().push(rel);
            }
        }
        for (s, l) in lines {
            self.spaces[s].lines.push(l);
        }
        for (s, frame_item, rel) in self_links {
            self.spaces[s].self_links.push((frame_item, rel));
        }
        let mut merged: Vec<_> = merged.into_iter().collect();
        // 顺序固定（HashMap 每次不同）。
        merged.sort_unstable_by_key(|&(k, _)| k);
        for ((s, a, b), rels) in merged {
            self.spaces[s].links.push(Link { a, b, rels, route: Arc::from([]) });
        }
        let e = &theme.edge;
        let avoid = channel::Avoid { clear: e.clear, turn: e.turn, crowd: e.crowd };
        let mut scratch = channel::Scratch::default();
        for s in 0..self.spaces.len() {
            self.route(snap, &avoid, e.lane, &mut scratch, s);
        }
    }

    /// 空间 s 里的线（先真实的线、再合并线，这个先后也是并排的先后）各自绕开别的纸，再一起并排（channel.rs）。
    fn route(&mut self, snap: &Snapshot, avoid: &channel::Avoid, lane: f32, scratch: &mut channel::Scratch, s: usize) {
        let sp = &self.spaces[s];
        let pairs: Vec<(usize, usize)> = sp.lines.iter().map(|l| (l.a, l.b)).chain(sp.links.iter().map(|l| (l.a, l.b))).collect();
        if pairs.is_empty() {
            return;
        }
        let at = |k: usize| rect(snap, &self.items[k]).map(|v| v as f32);
        let near = |r: Rect, skip: [usize; 2]| -> Vec<Rect> {
            let lo = [r[0] as f64, r[1] as f64];
            self.within(s, lo, [r[2] as f64, r[3] as f64]).filter(|k| !skip.contains(k)).map(at).collect()
        };
        let routes: Vec<Option<Vec<Point>>> = pairs.iter().map(|&(a, b)| channel::route(at(a), at(b), avoid, scratch, |r| near(r, [a, b]))).collect();
        // 两头叠着的没有走法，不参加并排。
        let kept: Vec<usize> = (0..pairs.len()).filter(|&i| routes[i].is_some()).collect();
        let mut drawn: Vec<Vec<Point>> = routes.into_iter().flatten().collect();
        let ends: Vec<(Rect, Rect)> = kept.iter().map(|&i| (at(pairs[i].0), at(pairs[i].1))).collect();
        channel::nudge(&mut drawn, &ends, lane, |r| near(r, [usize::MAX; 2]));
        let mut out: Vec<Arc<[Point]>> = vec![Arc::from([]); pairs.len()];
        for (i, r) in kept.into_iter().zip(drawn) {
            out[i] = Arc::from(r);
        }
        let sp = &mut self.spaces[s];
        let n = sp.lines.len();
        for (l, r) in sp.lines.iter_mut().zip(&out) {
            l.route = r.clone();
        }
        for (l, r) in sp.links.iter_mut().zip(&out[n..]) {
            l.route = r.clone();
        }
    }
}

/// 一个子项在所在空间里占的矩形（局部坐标）：R 树和绕开都按它。
fn rect(snap: &Snapshot, item: &Item) -> [f64; 4] {
    let (p, z) = (snap.instances[item.inst].pos, item.size);
    [p[0] - z[0] / 2.0, p[1] - z[1] / 2.0, p[0] + z[0] / 2.0, p[1] + z[1] / 2.0]
}

/// 一条关系画成什么样：类型样式盖上状态；主题里没有这个类型的不画。连线、换代表、悬停拆线都从这里取。
pub(crate) fn style_of(theme: &Theme, r: &Relation) -> Option<EdgeStyle> {
    let sub = match &r.kind {
        RelationKind::Semantic(t) => Some(t.as_str()),
        _ => None,
    };
    theme.edge.styled(r.kind.theme_key(), sub, r.status.word())
}

fn blank(owner: Option<usize>, origin: [f64; 2], tint: Option<String>) -> Space {
    Space { owner, origin, children: Vec::new(), strokes: Vec::new(), lines: Vec::new(), links: Vec::new(), self_links: Vec::new(), tint, title: f64::INFINITY, frame_short: f64::INFINITY, components: Vec::new(), tree: RTree::new() }
}

/// 框的色板：框自己的实例覆盖写了 tint（主人挑的，或命令层新建时取的，ui-redesign.md「区域色」）就用它；
/// 根空间的框没有就用所在区域的。嵌着的框不再借外面的色（命令层在建、搬进去时给它取了自己的）。
fn tint(basis: &Basis, snap: &Snapshot, k: usize, items: &[Item]) -> Option<String> {
    let inst = &snap.instances[items[k].inst];
    let patch = |id| basis.patches.get(id).and_then(Option::as_ref).and_then(|p| p.tint.clone());
    patch(&inst.id).or_else(|| if inst.parent.is_none() { patch(&inst.region) } else { None })
}

/// 卡片级正文的字号：全局 [node.card] 合并出来的。
fn card_body(theme: &Theme) -> f32 {
    theme.resolve(std::iter::once(theme.node.get(Lod::Card))).body.size
}

/// 一个看得见的空间到当前空间的换算：局部点 q → q·s + t（平移加等比，已含各层展开插值）；
/// `size` 是局部一个单位在当前空间里多大（不含插值，卡在散开时不缩），`alpha` 是从外到里各层进度的乘积，
/// `open` 是这一帧算不算展开（正在收起的框里的框不再展开）。
#[derive(Clone, Copy, PartialEq)]
pub struct Xf {
    pub s: f64,
    pub t: [f64; 2],
    pub size: f64,
    pub alpha: f32,
    pub open: bool,
}

impl Xf {
    /// 当前空间自己。
    pub const IDENTITY: Xf = Xf { s: 1.0, t: [0.0, 0.0], size: 1.0, alpha: 1.0, open: true };

    pub fn map(&self, q: [f64; 2]) -> [f64; 2] {
        [q[0] * self.s + self.t[0], q[1] * self.s + self.t[1]]
    }
}

/// 展开（或正在展开 / 收起）的框，任意一层（walk.rs 挑出来，从外往里）：`item` 是它在 `SpaceView::items` 里的下标，
/// `space` 是它里面那个空间，`lvl` 是它里面那一层的级别（按自己的有效缩放带回差），`parent` 是外面那个展开的框在表里的下标（直接在当前空间里的是 None），`xf` 是它里面到当前空间的换算。
/// 子框的换算由父框的算一次（walk.rs），这里只存结果。
#[derive(Clone, Copy, PartialEq)]
pub struct Open {
    pub item: usize,
    pub frame: Id,
    pub space: usize,
    pub parent: Option<usize>,
    pub lvl: Lod,
    pub xf: Xf,
}

/// 这一帧看得见的空间：当前空间和展开的框（任意层）。笔迹、组件按自己的空间查这里：
/// 看得见的就换算到当前空间，别处的不画。
pub struct Shown<'a> {
    sp: &'a SpaceView,
    cur: usize,
    open: Vec<Open>,
}

/// 一个看得见的空间到当前空间的换算。
#[derive(Clone, Copy)]
pub struct Place {
    xf: Xf,
}

impl<'a> Shown<'a> {
    pub fn new(sp: &'a SpaceView, cur: usize, open: Vec<Open>) -> Shown<'a> {
        Shown { sp, cur, open }
    }

    /// 用完把展开表还回去，下一帧接着用，不重新分配。
    pub fn release(self) -> Vec<Open> {
        let mut o = self.open;
        o.clear();
        o
    }

    /// 当前空间和展开的框里的空间（`SpaceView::spaces` 下标，从外往里）。
    pub fn spaces(&self) -> impl Iterator<Item = usize> + '_ {
        std::iter::once(self.cur).chain(self.open.iter().map(|o| o.space))
    }

    /// 展开的框（从外往里）。
    pub fn opened(&self) -> &[Open] {
        &self.open
    }

    /// 空间 `space` 这一帧看不看得见；看得见就给它到当前空间的换算。
    pub fn place_in(&self, space: usize) -> Option<Place> {
        if space == self.cur {
            return Some(Place { xf: Xf::IDENTITY });
        }
        self.open.iter().find(|o| o.space == space).map(|o| Place { xf: o.xf })
    }

    /// 按空间父级（框的实例 id，None 是根空间）找：组件、笔迹记的是 `parent`。
    pub fn place(&self, parent: Option<Id>) -> Option<Place> {
        let space = match parent {
            None => 0,
            Some(id) => self.sp.items[*self.sp.at.get(&id)?].frame?,
        };
        self.place_in(space)
    }
}

impl Place {
    /// 这个空间里的点 → 当前空间的坐标。
    pub fn map(&self, q: [f64; 2]) -> [f64; 2] {
        self.xf.map(q)
    }

    /// `map` 是平移加等比缩放：q → q·s + t，返回 (s, t)。
    pub fn affine(&self) -> (f64, [f64; 2]) {
        (self.xf.s, self.xf.t)
    }

    /// 这个空间里一个单位在当前空间里多大。
    pub fn scale(&self) -> f64 {
        self.xf.size
    }

    /// 各层展开 / 收起的进度乘起来：框里的东西跟着淡入淡出。
    pub fn alpha(&self) -> f32 {
        self.xf.alpha
    }
}
