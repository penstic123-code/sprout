//! 换代表（design/recursive-expand.md 第 4 节）：一条关系画在两头各自"往上找到的第一个这一帧摊开可见的东西"之间。
//! 复合图里展开、收起子图时把边提到收起的父节点上（cytoscape.js-expand-collapse 的 meta-edge）是同一个做法。
//! 是（后台缓存、看得见的空间、远看与否）的函数；只扫看得见的空间里的线。
//! 远看时一个空间的结果只和它自己有关（合并线不拆，名额和并排都只在兄弟之间）：按空间算一次留着，平移、缩放只算新看见的空间。
//! 近看时代表和名额跨空间，看得见的这批空间变了就整份重算（近看看得见的空间少）。
//! 远看时合并线不拆：两个框之间只画后台合好的那一条（框边到框边），框摊开着也一样——拆回卡到卡的线远看是一捆并排挤成粗黑的总线。
//! 画的走法（并排平移、按线的方向倒过来）也在这里算好，画的那一帧只换坐标。
//! 只是规则，不画（画在 board.rs）。

use std::{collections::{BTreeMap, HashMap}, ops::Range, sync::Arc};

use kb_domain::Snapshot;
use kb_theme::{EdgeStyle, Theme};

use crate::{
    cull::Key,
    draw::Point,
    route,
    space::{SpaceView, style_of, sure},
};

/// 这一组展开状态下的一条线：两头的代表（`SpaceView::items` 下标）和画的走法。
pub struct Lifted {
    pub a: usize,
    pub b: usize,
    /// 走法所在的空间（`path` 的局部坐标系）。
    pub space: usize,
    /// 从 a 到 b 的直角走法：几条线共用那对兄弟的走法（换了代表的线）时已整条平移开（各排第几条乘 `[edge] lane`），并排不压；
    /// 线头接到框里的卡上由 route::line 在画的时候做。空的：两头叠着没有走法。
    pub path: Vec<Point>,
    pub kind: Kind,
}

pub enum Kind {
    /// 关系两头正好就是这两个代表：画真实的线（按关系类型的线型）。
    /// sure：两头的卡都已确认（space.rs `sure`，预算排先后用）。
    Real { rel: usize, style: EdgeStyle, sure: bool },
    /// 并成一条合并线：`rels` 是合进来的关系在 `Lift::rels` 里的那一段；`top` 是两头各自最粗的前 `[space] lines` 条之内。
    Bundle { rels: Range<u32>, top: bool },
}

/// 排并排之前的一条线。走法按合并线的方向（a 头在 `Link::a` 那边）。
struct Draft {
    a: usize,
    b: usize,
    /// 共用走法所在的空间。
    space: usize,
    /// 后台算好的那对兄弟的直角走法（`Line::route` / `Link::route`，共用不复制；同一条走法的几条线按它分组并排）。
    route: Arc<[Point]>,
    /// a 头在合并线的 b 那边（真实的线按关系的方向，a 是 from）：平移后整条倒过来。
    flip: bool,
    /// 共用一条走法时排第几，以正中为 0。
    lane: f32,
    kind: Kind,
}

#[derive(Default)]
pub struct Lift {
    /// （后台缓存的键，远看）：变了整份作废。
    key: Option<(Key, bool)>,
    /// 这一帧看得见的空间。
    shown: SpaceSet,
    /// 这一帧的集合先填这里再和 `shown` 比，两张表来回换、不每帧分配。
    next: SpaceSet,
    /// 一次算出来的一批接在后面，批内按（a 所在空间, a）排好：每帧只从画出来的子项找它是 a 端的线，不扫全部。
    out: Vec<Lifted>,
    rels: Vec<usize>,
    /// 空间 → 以它里面的子项为 a 端的线在 `out` 的哪一段；None：还没算。
    spans: Vec<Option<(u32, u32)>>,
    /// 子项（`SpaceView::items` 下标）→ 以它为 a 端的线在 `out` 的哪一段（没有线是空段）。为什么不在空间那一段里二分：
    /// 平铺一万张远看时每帧几千个画出来的子项各二分两次、一段上万条大结构体，光找线就一毫秒多（量过）；按下标直接取。
    by_a: Vec<(u32, u32)>,
}

/// 空间下标的位图。为什么不用 `Vec` 的 `contains`：一张大地图远看时上万个框摊开着，每条线沿父链逐层问"看得见吗"，
/// 列表查是空间数乘线数。顺带它不记先后：同一批空间换了遍历次序不算变。
#[derive(Default, PartialEq)]
struct SpaceSet(Vec<u64>);

impl SpaceSet {
    fn fill(&mut self, len: usize, spaces: &[usize]) {
        self.0.clear();
        self.0.resize(len.div_ceil(64), 0);
        for &s in spaces {
            self.0[s / 64] |= 1 << (s % 64);
        }
    }

    fn has(&self, s: usize) -> bool {
        self.0[s / 64] & (1 << (s % 64)) != 0
    }

    /// 从小到大。
    fn iter(&self) -> impl Iterator<Item = usize> + '_ {
        self.0.iter().enumerate().flat_map(|(w, &bits)| std::iter::successors((bits != 0).then_some(bits), |b| (b & (b - 1) != 0).then_some(b & (b - 1))).map(move |b| w * 64 + b.trailing_zeros() as usize))
    }
}

impl Lift {
    /// 用于预留候选表。包含最近可见的空间，实际画哪些线仍取决于这一帧画出来的端点。
    pub(crate) fn line_count(&self) -> usize { self.out.len() }

    /// `spaces` 是这一帧看得见的空间（当前空间、展开的框，树状图里还有被拉出来的框）；`far`：远看（合并线不拆）。
    /// 结果只和这批空间是哪几个有关、和给的先后无关（按下标从小到大算）。
    /// 返回这次算了没有（bench 报）。
    pub fn update(&mut self, key: Key, sp: &SpaceView, snap: &Snapshot, theme: &Theme, spaces: &[usize], far: bool) -> bool {
        self.next.fill(sp.spaces.len(), spaces);
        if self.key != Some((key, far)) || (!far && self.next != self.shown) {
            self.key = Some((key, far));
            self.out.clear();
            self.rels.clear();
            self.spans.clear();
            self.spans.resize(sp.spaces.len(), None);
            self.by_a.clear();
            self.by_a.resize(sp.items.len(), (0, 0));
        }
        std::mem::swap(&mut self.shown, &mut self.next);
        let todo: Vec<usize> = self.shown.iter().filter(|&s| self.spans[s].is_none()).collect();
        if todo.is_empty() {
            return false;
        }
        self.add(sp, snap, theme, &todo, far);
        true
    }

    /// 算 `todo` 这批空间的线接到后面。近看时 `todo` 总是看得见的全部。
    fn add(&mut self, sp: &SpaceView, snap: &Snapshot, theme: &Theme, todo: &[usize], far: bool) {
        let set = &self.shown;
        let (out, pool) = (&mut self.out, &mut self.rels);
        let start = out.len();
        let shown = |s: usize| set.has(s);
        let open = |k: usize| sp.items[k].frame.is_some_and(shown);
        // 代表：自己和往外的框里，第一个所在空间看得见的。
        let rep = |k: usize| sp.ancestors(k).find(|&x| shown(sp.items[x].space));
        let plain = |a: usize, b: usize, space: usize, route: &Arc<[Point]>, kind: Kind| Draft { a, b, space, route: route.clone(), flip: false, lane: 0.0, kind };
        let mut drafts = Vec::new();
        // 拆开后重新分组的合并线：键是两头代表（按合并线的方向），值是所在空间、那对兄弟的走法、合进来的关系。BTreeMap 让顺序固定。
        let mut groups: BTreeMap<(usize, usize), (usize, Arc<[Point]>, Vec<usize>)> = BTreeMap::new();
        for &s in todo {
            for l in &sp.spaces[s].lines {
                drafts.push(plain(l.a, l.b, s, &l.route, Kind::Real { rel: l.rel, style: l.style, sure: l.sure }));
            }
            for link in &sp.spaces[s].links {
                // 两头都没展开、或远看：照旧是后台合好的那条。
                if far || (!open(link.a) && !open(link.b)) {
                    let start = pool.len() as u32;
                    pool.extend(&link.rels);
                    drafts.push(plain(link.a, link.b, s, &link.route, Kind::Bundle { rels: start..pool.len() as u32, top: false }));
                    continue;
                }
                // 一头或两头展开了：按两头的代表重新分组；换了代表的线用这对兄弟的走法，画的时候线头接到框里的卡上（route::line），框里那一小段不另绕。
                for &r in &link.rels {
                    let rel = &snap.relations[r];
                    let (Some(&fa), Some(&fb)) = (sp.owner.get(&rel.from), sp.owner.get(&rel.to)) else { continue };
                    let (Some(x), Some(y)) = (rep(fa), rep(fb)) else { continue };
                    if x == y {
                        continue;
                    }
                    // 代表都在合并线某一头的框里（或就是那头）：from 的代表不在 a 头就是倒着的。
                    let flip = !sp.ancestors(x).any(|c| c == link.a);
                    match style_of(theme, rel) {
                        Some(style) if x == fa && y == fb => drafts.push(Draft { a: x, b: y, space: s, route: link.route.clone(), flip, lane: 0.0, kind: Kind::Real { rel: r, style, sure: sure(snap, rel) } }),
                        _ => groups.entry(if flip { (y, x) } else { (x, y) }).or_insert_with(|| (s, link.route.clone(), Vec::new())).2.push(r),
                    }
                }
            }
            if !far {
                // 祖先框与框内后代卡片/子框之间的显式语义关系：框展开时拆出真实连线，保证用户创建的关系可见可删。
                for &(frame_item, r) in &sp.spaces[s].self_links {
                    if !open(frame_item) {
                        continue;
                    }
                    let rel = &snap.relations[r];
                    let (Some(&fa), Some(&fb)) = (sp.owner.get(&rel.from), sp.owner.get(&rel.to)) else { continue };
                    let (Some(x), Some(y)) = (rep(fa), rep(fb)) else { continue };
                    if x != y
                        && let Some(style) = style_of(theme, rel)
                    {
                        drafts.push(Draft { a: x, b: y, space: s, route: Arc::from([]), flip: false, lane: 0.0, kind: Kind::Real { rel: r, style, sure: sure(snap, rel) } });
                    }
                }
            }
        }
        for ((a, b), (space, route, rels)) in groups {
            let start = pool.len() as u32;
            pool.extend(rels);
            drafts.push(Draft { a, b, space, route, flip: false, lane: 0.0, kind: Kind::Bundle { rels: start..pool.len() as u32, top: false } });
        }
        rank(&mut drafts, sp.config.lines);
        lanes(&mut drafts);
        out.extend(drafts.into_iter().map(|d| {
            // 平移在合并线的方向上做（lane 是按它排的），再按线的方向倒过来。
            let mut path = route::offset(&d.route, d.lane * theme.edge.lane);
            if d.flip {
                path.reverse();
            }
            Lifted { a: d.a, b: d.b, space: d.space, path, kind: d.kind }
        }));
        // 稳定排序：同一个 a 的几条线保持算出来的先后。
        let space_of = |l: &Lifted| sp.items[l.a].space;
        out[start..].sort_by_key(|l| (space_of(l), l.a));
        let mut at = start;
        // `todo` 从小到大，和排好的这一段同序：一遍切开。
        for &s in todo {
            let len = out[at..].iter().take_while(|l| space_of(l) == s).count();
            self.spans[s] = Some((at as u32, (at + len) as u32));
            at += len;
        }
        // 同一个 a 的线挨着（按 (空间, a) 排过）：一遍记下每个 a 的那一段。
        let mut i = start;
        while i < out.len() {
            let a = out[i].a;
            let len = out[i..].iter().take_while(|l| l.a == a).count();
            self.by_a[a] = (i as u32, (i + len) as u32);
            i += len;
        }
    }

    /// 代表 `k`（在空间 `space` 里）是 a 端的线。这一帧看不见的空间没有线（缓存里可能还留着）。
    pub fn from(&self, k: usize, space: usize) -> &[Lifted] {
        if self.spans.get(space).copied().flatten().is_none() || !self.shown.has(space) {
            return &[];
        }
        let (lo, hi) = self.by_a[k];
        &self.out[lo as usize..hi as usize]
    }

    /// 一条合并线合进来的关系（`snap.relations` 下标）。
    pub fn rels(&self, r: &Range<u32>) -> &[usize] {
        &self.rels[r.start as usize..r.end as usize]
    }
}

/// 共用一条走法的几条线并排排开，只数画出来的（真实的线和两头名额之内的合并线），没画的合并线不占位置。
/// 先后按出现的先后（空间、线、分组都是定序的）。
fn lanes(ds: &mut [Draft]) {
    let mut by: HashMap<*const Point, Vec<usize>> = HashMap::new();
    for (i, d) in ds.iter().enumerate().filter(|(_, d)| !d.route.is_empty() && !matches!(d.kind, Kind::Bundle { top: false, .. })) {
        by.entry(d.route.as_ptr()).or_default().push(i);
    }
    for v in by.values() {
        let mid = (v.len() - 1) as f32 / 2.0;
        for (m, &i) in v.iter().enumerate() {
            ds[i].lane = m as f32 - mid;
        }
    }
}

/// 每个代表只留最粗的前 n 条合并线：粗的先，同样粗按两头的下标；两头都还有名额才画，画了才占名额。
fn rank(ds: &mut [Draft], n: usize) {
    let mut order: Vec<usize> = (0..ds.len()).filter(|&i| matches!(ds[i].kind, Kind::Bundle { .. })).collect();
    let count = |d: &Draft| match &d.kind {
        Kind::Bundle { rels, .. } => rels.len(),
        Kind::Real { .. } => 0,
    };
    order.sort_by(|&x, &y| count(&ds[y]).cmp(&count(&ds[x])).then((ds[x].a, ds[x].b).cmp(&(ds[y].a, ds[y].b))));
    let mut used: HashMap<usize, usize> = HashMap::new();
    for i in order {
        let (a, b) = (ds[i].a, ds[i].b);
        let pass = used.get(&a).copied().unwrap_or(0) < n && used.get(&b).copied().unwrap_or(0) < n;
        if pass {
            *used.entry(a).or_default() += 1;
            *used.entry(b).or_default() += 1;
        }
        if let Kind::Bundle { top, .. } = &mut ds[i].kind {
            *top = pass;
        }
    }
}
