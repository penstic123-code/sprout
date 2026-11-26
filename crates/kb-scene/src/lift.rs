//! 换代表（design/recursive-expand.md 第 4 节）：一条关系画在两头各自"往上找到的第一个这一帧摊开可见的东西"之间。
//! 复合图里展开、收起子图时把边提到收起的父节点上（cytoscape.js-expand-collapse 的 meta-edge）是同一个做法。
//! 是（后台缓存、看得见的空间）的函数：只在展开集合变了时重算，平移、缩放不重算；只扫看得见的空间里的线。
//! 只是规则，不画（画在 board.rs）。

use std::{collections::{BTreeMap, HashMap}, ops::Range, sync::Arc};

use kb_domain::Snapshot;
use kb_theme::{EdgeStyle, Theme};

use crate::{
    cull::Key,
    draw::Point,
    space::{SpaceView, style_of},
};

/// 这一组展开状态下的一条线：两头的代表（`SpaceView::items` 下标），走法在哪个空间（`route` 的局部坐标系）。
pub struct Lifted {
    pub a: usize,
    pub b: usize,
    pub space: usize,
    /// 后台算好的直角走法（`Line::route` / `Link::route`，共用不复制）。
    pub route: Arc<[Point]>,
    /// 同一条走法被几条线共用时（换了代表的线都用那对兄弟的走法）这条排第几，以正中为 0：画的时候整条平移 lane 个 `[edge] lane`，并排不压。
    pub lane: f32,
    pub kind: Kind,
}

pub enum Kind {
    /// 关系两头正好就是这两个代表：画真实的线（按关系类型的线型）。
    Real { rel: usize, style: EdgeStyle },
    /// 并成一条合并线：`rels` 是合进来的关系在 `Lift::rels` 里的那一段；`top` 是两头各自最粗的前 `[space] lines` 条之内。
    Bundle { rels: Range<u32>, top: bool },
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
        // 拆开后重新分组的合并线：键是两头代表（小的在前），值是所在空间、那对兄弟的走法、合进来的关系。BTreeMap 让顺序固定。
        let mut groups: BTreeMap<(usize, usize), (usize, Arc<[Point]>, Vec<usize>)> = BTreeMap::new();
        for (i, &s) in spaces.iter().enumerate() {
            if spaces[..i].contains(&s) {
                continue;
            }
            for l in &sp.spaces[s].lines {
                out.push(Lifted { a: l.a, b: l.b, space: s, route: l.route.clone(), lane: 0.0, kind: Kind::Real { rel: l.rel, style: l.style } });
            }
            for link in &sp.spaces[s].links {
                // 两头都没展开：照旧是后台合好的那条。
                if !open(link.a) && !open(link.b) {
                    let start = pool.len() as u32;
                    pool.extend(&link.rels);
                    out.push(Lifted { a: link.a, b: link.b, space: s, route: link.route.clone(), lane: 0.0, kind: Kind::Bundle { rels: start..pool.len() as u32, top: false } });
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
                    match style_of(theme, rel) {
                        Some(style) if x == fa && y == fb => out.push(Lifted { a: x, b: y, space: s, route: link.route.clone(), lane: 0.0, kind: Kind::Real { rel: r, style } }),
                        _ => groups.entry((x.min(y), x.max(y))).or_insert_with(|| (s, link.route.clone(), Vec::new())).2.push(r),
                    }
                }
            }
        }
        for ((a, b), (space, route, rels)) in groups {
            let start = pool.len() as u32;
            pool.extend(rels);
            out.push(Lifted { a, b, space, route, lane: 0.0, kind: Kind::Bundle { rels: start..pool.len() as u32, top: false } });
        }
        lanes(out);
        rank(out, sp.config.lines);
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

/// 共用一条走法的几条线按出现的先后排开（先后固定：空间、线、分组都是定序的）。
fn lanes(out: &mut [Lifted]) {
    let mut by: HashMap<*const Point, Vec<usize>> = HashMap::new();
    for (i, l) in out.iter().enumerate().filter(|(_, l)| !l.route.is_empty()) {
        by.entry(l.route.as_ptr()).or_default().push(i);
    }
    for v in by.values() {
        let mid = (v.len() - 1) as f32 / 2.0;
        for (m, &i) in v.iter().enumerate() {
            out[i].lane = m as f32 - mid;
        }
    }
}

/// 每个代表只留最粗的前 n 条合并线：粗的先，同样粗按两头的下标；两头都还有名额才画，画了才占名额。
fn rank(out: &mut [Lifted], n: usize) {
    let mut order: Vec<usize> = (0..out.len()).filter(|&i| matches!(out[i].kind, Kind::Bundle { .. })).collect();
    let count = |l: &Lifted| match &l.kind {
        Kind::Bundle { rels, .. } => rels.len(),
        Kind::Real { .. } => 0,
    };
    order.sort_by(|&x, &y| count(&out[y]).cmp(&count(&out[x])).then((out[x].a, out[x].b).cmp(&(out[y].a, out[y].b))));
    let mut used: HashMap<usize, usize> = HashMap::new();
    for i in order {
        let (a, b) = (out[i].a, out[i].b);
        let pass = used.get(&a).copied().unwrap_or(0) < n && used.get(&b).copied().unwrap_or(0) < n;
        if pass {
            *used.entry(a).or_default() += 1;
            *used.entry(b).or_default() += 1;
        }
        if let Kind::Bundle { top, .. } = &mut out[i].kind {
            *top = pass;
        }
    }
}
