//! 换代表（design/recursive-expand.md 第 4 节）：一条关系画在两头各自"往上找到的第一个这一帧摊开可见的东西"之间。
//! 复合图里展开、收起子图时把边提到收起的父节点上（cytoscape.js-expand-collapse 的 meta-edge）是同一个做法。
//! 是（后台缓存、看得见的空间）的函数：只在展开集合变了时重算，平移、缩放不重算；只扫看得见的空间里的线。
//! 画的走法（并排平移、换了代表的线接上框里那一小段）也在这里接好，画的那一帧只换坐标。
//! 只是规则，不画（画在 board.rs）。

use std::{collections::{BTreeMap, HashMap}, ops::Range, sync::Arc};

use kb_domain::Snapshot;
use kb_theme::{EdgeStyle, Theme};

use crate::{
    cull::Key,
    draw::Point,
    route,
    space::{Link, SpaceView, style_of},
};

/// 这一组展开状态下的一条线：两头的代表（`SpaceView::items` 下标）和画的走法。
pub struct Lifted {
    pub a: usize,
    pub b: usize,
    /// 从 a 到 b 接起来的几段，各是（空间，那个空间局部坐标的折线），画的时候各自换到屏幕再用 `route::join` 接上。
    /// 换了代表的线是：a 头框里各层那一小段（从里往外）、那对兄弟的走法、b 头框里各层那一小段（从外往里）。
    /// 几条线共用那对兄弟的走法时已整条平移开（各排第几条乘 `[edge] lane`），并排不压。空的：两头叠着没有走法。
    pub path: Vec<(usize, Vec<Point>)>,
    pub kind: Kind,
}

pub enum Kind {
    /// 关系两头正好就是这两个代表：画真实的线（按关系类型的线型）。
    Real { rel: usize, style: EdgeStyle },
    /// 并成一条合并线：`rels` 是合进来的关系在 `Lift::rels` 里的那一段；`top` 是两头各自最粗的前 `[space] lines` 条之内。
    Bundle { rels: Range<u32>, top: bool },
}

/// 排并排之前的一条线。走法、框里那一小段都按合并线的方向（a 头在 `Link::a` 那边）。
struct Draft {
    a: usize,
    b: usize,
    /// 共用走法所在的空间。
    space: usize,
    /// 后台算好的那对兄弟的直角走法（`Line::route` / `Link::route`，共用不复制；同一条走法的几条线按它分组并排）。
    route: Arc<[Point]>,
    /// 两头框里各层那一小段（空间，从框边往里的折线，`Link::inner`），从外往里。
    ins: [Vec<(usize, Arc<[Point]>)>; 2],
    /// a 头在合并线的 b 那边（真实的线按关系的方向，a 是 from）：接好后整条倒过来。
    flip: bool,
    /// 共用一条走法时排第几，以正中为 0。
    lane: f32,
    kind: Kind,
}

#[derive(Default)]
pub struct Lift {
    /// （后台缓存的键，看得见的空间）：这两样变了才重算。
    key: Option<(Key, Vec<usize>)>,
    /// 按 a 端排好：每帧只从画出来的子项找它是 a 端的线，不扫全部。
    out: Vec<Lifted>,
    rels: Vec<usize>,
}

impl Lift {
    /// `spaces` 是这一帧看得见的空间（当前空间、展开的框，树状图里还有被拉出来的框）。
    pub fn update(&mut self, key: Key, sp: &SpaceView, snap: &Snapshot, theme: &Theme, spaces: &[usize]) {
        if self.key.as_ref().is_some_and(|(k, s)| *k == key && s == spaces) {
            return;
        }
        self.key = Some((key, spaces.to_vec()));
        let (out, pool) = (&mut self.out, &mut self.rels);
        out.clear();
        pool.clear();
        let shown = |s: usize| spaces.contains(&s);
        let open = |k: usize| sp.items[k].frame.is_some_and(shown);
        // 代表：自己和往外的框里，第一个所在空间看得见的。
        let rep = |k: usize| sp.ancestors(k).find(|&x| shown(sp.items[x].space));
        // 代表 x 在合并线 top 那头的框里各层那一小段（从外往里）；哪层没算出来，再往里的也不接（route::line 从那层的框边拐两下接过去）。
        let inside = |x: usize, top: usize, link: &Link| -> Vec<(usize, Arc<[Point]>)> {
            let mut chain: Vec<usize> = sp.ancestors(x).take_while(|&c| c != top).collect();
            chain.reverse();
            chain.into_iter().map_while(|c| link.inner.get(&c).map(|r| (sp.items[c].space, r.clone()))).collect()
        };
        let plain = |a: usize, b: usize, space: usize, route: &Arc<[Point]>, kind: Kind| Draft { a, b, space, route: route.clone(), ins: [Vec::new(), Vec::new()], flip: false, lane: 0.0, kind };
        let mut drafts = Vec::new();
        // 拆开后重新分组的合并线：键是两头代表（按合并线的方向），值是所在空间、那条合并线、合进来的关系。BTreeMap 让顺序固定。
        let mut groups: BTreeMap<(usize, usize), (usize, &Link, Vec<usize>)> = BTreeMap::new();
        for (i, &s) in spaces.iter().enumerate() {
            if spaces[..i].contains(&s) {
                continue;
            }
            for l in &sp.spaces[s].lines {
                drafts.push(plain(l.a, l.b, s, &l.route, Kind::Real { rel: l.rel, style: l.style }));
            }
            for link in &sp.spaces[s].links {
                // 两头都没展开：照旧是后台合好的那条。
                if !open(link.a) && !open(link.b) {
                    let start = pool.len() as u32;
                    pool.extend(&link.rels);
                    drafts.push(plain(link.a, link.b, s, &link.route, Kind::Bundle { rels: start..pool.len() as u32, top: false }));
                    continue;
                }
                // 一头或两头展开了：按两头的代表重新分组；换了代表的线用这对兄弟的走法，两头接上框里那一小段。
                for &r in &link.rels {
                    let rel = &snap.relations[r];
                    let (Some(&fa), Some(&fb)) = (sp.owner.get(&rel.from), sp.owner.get(&rel.to)) else { continue };
                    let (Some(x), Some(y)) = (rep(fa), rep(fb)) else { continue };
                    if x == y {
                        continue;
                    }
                    // 代表都在合并线某一头的框里（或就是那头）：from 的代表不在 a 头就是倒着的。
                    let flip = !sp.ancestors(x).any(|c| c == link.a);
                    let (xa, yb) = if flip { (y, x) } else { (x, y) };
                    match style_of(theme, rel) {
                        Some(style) if x == fa && y == fb => drafts.push(Draft {
                            a: x,
                            b: y,
                            space: s,
                            route: link.route.clone(),
                            ins: [inside(xa, link.a, link), inside(yb, link.b, link)],
                            flip,
                            lane: 0.0,
                            kind: Kind::Real { rel: r, style },
                        }),
                        _ => groups.entry((xa, yb)).or_insert_with(|| (s, link, Vec::new())).2.push(r),
                    }
                }
            }
        }
        for ((a, b), (space, link, rels)) in groups {
            let start = pool.len() as u32;
            pool.extend(rels);
            let ins = [inside(a, link.a, link), inside(b, link.b, link)];
            drafts.push(Draft { a, b, space, route: link.route.clone(), ins, flip: false, lane: 0.0, kind: Kind::Bundle { rels: start..pool.len() as u32, top: false } });
        }
        rank(&mut drafts, sp.config.lines);
        lanes(&mut drafts);
        out.extend(drafts.into_iter().map(|d| Lifted { a: d.a, b: d.b, path: path(&d, sp, theme.edge.lane), kind: d.kind }));
        out.sort_by_key(|l| l.a);
    }

    /// 代表 `k` 是 a 端的线。
    pub fn from(&self, k: usize) -> &[Lifted] {
        let lo = self.out.partition_point(|l| l.a < k);
        let hi = self.out.partition_point(|l| l.a <= k);
        &self.out[lo..hi]
    }

    /// 一条合并线合进来的关系（`snap.relations` 下标）。
    pub fn rels(&self, r: &Range<u32>) -> &[usize] {
        &self.rels[r.start as usize..r.end as usize]
    }
}

/// 接好一条线的走法：框里那一小段、共用的走法，各自平移 lane 条（换成各自空间的单位：框里一层层缩小，接缝两侧平移得一样多）。
fn path(d: &Draft, sp: &SpaceView, unit: f32) -> Vec<(usize, Vec<Point>)> {
    if d.route.is_empty() {
        return Vec::new();
    }
    let off = d.lane * unit;
    let piece = |s: usize, pts: &[Point]| (s, route::offset(pts, off * (sp.scale_of(d.space) / sp.scale_of(s)) as f32));
    let mut out: Vec<(usize, Vec<Point>)> = d.ins[0].iter().rev().map(|(s, r)| piece(*s, &r.iter().rev().copied().collect::<Vec<_>>())).collect();
    out.push((d.space, route::offset(&d.route, off)));
    out.extend(d.ins[1].iter().map(|(s, r)| piece(*s, r)));
    if d.flip {
        out.reverse();
        for (_, p) in &mut out {
            p.reverse();
        }
    }
    out
}

/// 共用一条走法的几条线并排排开，只数画出来的（真实的线和两头名额之内的合并线），没画的合并线不占位置。
/// 先后看两头框里那一小段从哪一侧拐进来（`side`），拐向哪侧的排哪侧，出了框不交叉；分不出的按出现的先后（空间、线、分组都是定序的）。
fn lanes(ds: &mut [Draft]) {
    let mut by: HashMap<*const Point, Vec<usize>> = HashMap::new();
    for (i, d) in ds.iter().enumerate().filter(|(_, d)| !d.route.is_empty() && !matches!(d.kind, Kind::Bundle { top: false, .. })) {
        by.entry(d.route.as_ptr()).or_default().push(i);
    }
    for v in by.values_mut() {
        v.sort_by_key(|&i| side(&ds[i]));
        let mid = (v.len() - 1) as f32 / 2.0;
        for (m, &i) in v.iter().enumerate() {
            ds[i].lane = m as f32 - mid;
        }
    }
}

/// 两头框里那一小段各从共用走法的哪一侧拐进来，相加：+1 是 `route::offset` 往正方向平移的那侧（每段的法向 [dy, -dx]），
/// -1 另一侧，0 是直着进去或没有那一小段。框里是等比缩放，走向和外面一致，可以直接比。
fn side(d: &Draft) -> i32 {
    let sign = |v: f32| if v > 0.0 { 1 } else if v < 0.0 { -1 } else { 0 };
    let (r, n) = (&d.route, d.route.len());
    let turn = |ins: &[(usize, Arc<[Point]>)], p: Point, q: Point| {
        ins.first().filter(|(_, x)| x.len() > 2).map_or(0, |(_, x)| {
            let v = [x[2][0] - x[1][0], x[2][1] - x[1][1]];
            sign(v[0] * (q[1] - p[1]).signum() - v[1] * (q[0] - p[0]).signum())
        })
    };
    turn(&d.ins[0], r[0], r[1]) + turn(&d.ins[1], r[n - 2], r[n - 1])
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
