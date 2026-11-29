//! 换代表（design/recursive-expand.md 第 4 节）：一条关系画在两头各自"往上找到的第一个这一帧摊开可见的东西"之间。
//! 复合图里展开、收起子图时把边提到收起的父节点上（cytoscape.js-expand-collapse 的 meta-edge）是同一个做法。
//! 哪些东西能当线头照唯一的判断（walk.rs，R7）：画出来的卡、写着名字的区域；没画出来的卡往上接到代替它的最内层写着名字的区域，
//! 一路碰到只当背景的大区域就不画（它看不见边）。是（后台缓存、这几样集合、地图档与否）的函数，集合变了（只在换档、框进出画面时）整份重算。
//! 地图档只画合好的区域到区域的线（框里的卡不当线头，都接到区域上），框里没画东西的那对区域直接用后台合好的那条。
//! 画的走法（并排平移、按线的方向倒过来）也在这里算好，画的那一帧只换坐标。
//! 只是规则，不画（画在 board.rs）。

use std::{collections::{BTreeMap, HashMap}, ops::Range, sync::Arc};

use kb_domain::Snapshot;
use kb_theme::{EdgeStyle, Theme};

use crate::{
    cull::Key,
    draw::Point,
    route,
    space::{SpaceView, style_of},
    walk::{Ground, Role},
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
    Real { rel: usize, style: EdgeStyle },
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
    /// （后台缓存的键，地图档）：变了整份作废。
    key: Option<(Key, bool)>,
    /// 这一帧的几样集合。
    sets: Sets,
    /// 这一帧的先填这里再和 `sets` 比，两份来回换、不每帧分配。
    next: Sets,
    /// 按（a 所在空间, a）排好：每帧只从画出来的子项找它是 a 端的线，不扫全部。
    out: Vec<Lifted>,
    rels: Vec<usize>,
    /// 空间 → 以它里面的子项为 a 端的线在 `out` 的哪一段。
    spans: Vec<(u32, u32)>,
}

#[derive(Default, PartialEq)]
struct Sets {
    /// 卡画出来的空间（当前空间、打开的框、树状图拉出来的框）。
    cards: Bits,
    /// 里面有东西画出来、要看它的线的空间：上面那些，加只当背景、还能往下画一层的框里面。
    lines: Bits,
    /// 写着名字的框（项下标）。
    named: Bits,
    /// 只当背景的框（项下标）。
    back: Bits,
}

/// 下标的位图。为什么不用 `Vec` 的 `contains`：一张大地图远看时上万个框摊开着，每条线沿父链逐层问"看得见吗"，
/// 列表查是个数乘线数。顺带它不记先后：同一批换了遍历次序不算变。
#[derive(Default, PartialEq)]
struct Bits(Vec<u64>);

impl Bits {
    fn clear(&mut self, len: usize) {
        self.0.clear();
        self.0.resize(len.div_ceil(64), 0);
    }

    fn set(&mut self, i: usize) {
        self.0[i / 64] |= 1 << (i % 64);
    }

    fn has(&self, i: usize) -> bool {
        self.0.get(i / 64).is_some_and(|w| w & (1 << (i % 64)) != 0)
    }

    /// 从小到大。
    fn iter(&self) -> impl Iterator<Item = usize> + '_ {
        self.0.iter().enumerate().flat_map(|(w, &bits)| std::iter::successors((bits != 0).then_some(bits), |b| (b & (b - 1) != 0).then_some(b & (b - 1))).map(move |b| w * 64 + b.trailing_zeros() as usize))
    }
}

impl Lift {
    /// `spaces` 是这一帧卡看得见的空间（当前空间、打开的框，树状图里还有被拉出来的框），`grounds` 是 walk.rs 判出来的框；`far`：地图档。
    /// 结果只和这些是哪几个有关、和给的先后无关（按下标从小到大算）。返回这次算了没有（bench 报）。
    #[allow(clippy::too_many_arguments)]
    pub fn update(&mut self, key: Key, sp: &SpaceView, snap: &Snapshot, theme: &Theme, spaces: &[usize], grounds: &[Ground], far: bool) -> bool {
        let next = &mut self.next;
        for b in [&mut next.cards, &mut next.lines] {
            b.clear(sp.spaces.len());
        }
        for b in [&mut next.named, &mut next.back] {
            b.clear(sp.items.len());
        }
        for &s in spaces {
            next.cards.set(s);
            next.lines.set(s);
        }
        for g in grounds {
            if g.role.named() {
                next.named.set(g.item);
            }
            if g.role == Role::Back {
                next.back.set(g.item);
            }
            if matches!(g.role, Role::Back | Role::Shown(1..)) {
                next.lines.set(g.space);
            }
        }
        if self.key == Some((key, far)) && self.next == self.sets {
            return false;
        }
        self.key = Some((key, far));
        std::mem::swap(&mut self.sets, &mut self.next);
        self.out.clear();
        self.rels.clear();
        self.spans.clear();
        self.spans.resize(sp.spaces.len(), (0, 0));
        let todo: Vec<usize> = self.sets.lines.iter().collect();
        self.add(sp, snap, theme, &todo, far);
        true
    }

    /// 算 `todo` 这批空间的线。
    fn add(&mut self, sp: &SpaceView, snap: &Snapshot, theme: &Theme, todo: &[usize], far: bool) {
        let set = &self.sets;
        let (out, pool) = (&mut self.out, &mut self.rels);
        let open = |k: usize| sp.items[k].frame.is_some_and(|s| set.cards.has(s));
        // 框里有没有画出来的东西（打开着，或下面还画着一层框）。
        let inside = |k: usize| sp.items[k].frame.is_some_and(|s| set.lines.has(s));
        // 能当线头：写着名字的框；画出来的卡（地图档里只认合并线自己那一头的散卡 `ends`，框里的卡都接到区域上）。
        let stands = |k: usize, ends: [usize; 2]| match sp.items[k].frame {
            Some(_) => set.named.has(k),
            None => set.cards.has(sp.items[k].space) && (!far || ends.contains(&k)),
        };
        // 代表：自己和往外的框里第一个能当线头的；先碰到只当背景的框就没有。
        let rep = |k: usize, ends: [usize; 2]| sp.ancestors(k).take_while(|&x| !set.back.has(x)).find(|&x| stands(x, ends));
        // 一个套着另一个的两头之间没有线可画。
        let nested = |x: usize, y: usize| sp.ancestors(x).any(|c| c == y) || sp.ancestors(y).any(|c| c == x);
        let plain = |a: usize, b: usize, space: usize, route: &Arc<[Point]>, kind: Kind| Draft { a, b, space, route: route.clone(), flip: false, lane: 0.0, kind };
        let mut drafts = Vec::new();
        // 拆开后重新分组的合并线：键是两头代表（按合并线的方向），值是所在空间、那对兄弟的走法、合进来的关系。BTreeMap 让顺序固定。
        let mut groups: BTreeMap<(usize, usize), (usize, Arc<[Point]>, Vec<usize>)> = BTreeMap::new();
        for &s in todo {
            for l in &sp.spaces[s].lines {
                drafts.push(plain(l.a, l.b, s, &l.route, Kind::Real { rel: l.rel, style: l.style }));
            }
            for link in &sp.spaces[s].links {
                // 两头自己能当线头、里面又没画东西：就是后台合好的那条。
                let ends = [link.a, link.b];
                if ends.iter().all(|&k| stands(k, ends) && !inside(k)) {
                    let start = pool.len() as u32;
                    pool.extend(&link.rels);
                    drafts.push(plain(link.a, link.b, s, &link.route, Kind::Bundle { rels: start..pool.len() as u32, top: false }));
                    continue;
                }
                // 否则按两头的代表重新分组；换了代表的线用这对兄弟的走法，画的时候线头接到框里的卡上（route::line），框里那一小段不另绕。
                for &r in &link.rels {
                    let rel = &snap.relations[r];
                    let (Some(&fa), Some(&fb)) = (sp.owner.get(&rel.from), sp.owner.get(&rel.to)) else { continue };
                    let (Some(x), Some(y)) = (rep(fa, ends), rep(fb, ends)) else { continue };
                    if nested(x, y) {
                        continue;
                    }
                    // 代表都在合并线某一头的框里（或就是那头）：from 的代表不在 a 头就是倒着的。
                    let flip = !sp.ancestors(x).any(|c| c == link.a);
                    match style_of(theme, rel) {
                        Some(style) if !far && x == fa && y == fb => drafts.push(Draft { a: x, b: y, space: s, route: link.route.clone(), flip, lane: 0.0, kind: Kind::Real { rel: r, style } }),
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
                    let (Some(x), Some(y)) = (rep(fa, [fa, fb]), rep(fb, [fa, fb])) else { continue };
                    if x != y
                        && let Some(style) = style_of(theme, rel)
                    {
                        drafts.push(Draft { a: x, b: y, space: s, route: Arc::from([]), flip: false, lane: 0.0, kind: Kind::Real { rel: r, style } });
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
        out.sort_by_key(|l| (space_of(l), l.a));
        let mut at = 0;
        // `todo` 从小到大，和排好的这一段同序：一遍切开。
        for &s in todo {
            let len = out[at..].iter().take_while(|l| space_of(l) == s).count();
            self.spans[s] = (at as u32, (at + len) as u32);
            at += len;
        }
    }

    /// 代表 `k`（在空间 `space` 里）是 a 端的线。这一帧看不见的空间没有线（缓存里可能还留着）。
    pub fn from(&self, k: usize, space: usize) -> &[Lifted] {
        let Some(&(lo, hi)) = self.spans.get(space) else { return &[] };
        let v = &self.out[lo as usize..hi as usize];
        &v[v.partition_point(|l| l.a < k)..v.partition_point(|l| l.a <= k)]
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
