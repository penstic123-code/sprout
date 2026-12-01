//! 让地方（design/map.md 第 8 节）：纯函数，只看矩形。往一个空间里放东西、或一块区域长大压到了兄弟时，
//! 算出"放哪、哪些兄弟往外挪多少"，挪得越少越好。AI 放卡、卡搬进框、"让开"钮都走这里，不各写一份。
//!
//! 一条链 `Level`：第 0 层是东西要放进去的空间，往后一层层是装着它的框所在的空间，最后一层是根空间（没有框）。
//! 三步：1 容器里有空处就放那里；2 没有，往容器外最空的一边长，东西放在框身那一边外面；
//! 3 长出去压到兄弟：沿着压过来的方向把兄弟往外推，正好推开（加 `gap`），被推的再压到别人就接着推，所以相对先后不变；
//! `busy` 里的不推（压着就压着）。容器长大又可能压到外层的兄弟，外层再来一遍，直到根。

use std::collections::HashSet;

use kb_domain::Id;

use crate::{
    place::{free_spot_in, Rect},
    space::Geometry,
};

/// 一块区域（框）：`rect` 是整个框（含名字版面）在外层空间里的位置，`body` 是框身在本层局部坐标里的位置，
/// `scale` 是局部 → 外层的比例，`pad` 是这块框自己的留白（外层单位，和 `space.rs measure` 同一个数），
/// `g` 只为了问名字版面的高（`Geometry::band`）：框身长大名字版面跟着变高、往上长，这条公式只在 `space.rs`。
/// 几何由 `space.rs` 算（`Spaces::levels`），这里不认识版面。
#[derive(Clone, Copy, Debug)]
pub struct Container {
    pub id: Id,
    pub rect: Rect,
    pub body: Rect,
    pub scale: f64,
    pub pad: f64,
    pub g: Geometry,
}

/// 一个空间：里面直接摆着的东西（id、矩形，本层局部坐标），和装着这个空间的框（根空间没有）。
#[derive(Clone, Debug)]
pub struct Level {
    pub sibs: Vec<(Id, Rect)>,
    pub frame: Option<Container>,
}

/// 结果：新东西的中心（第 0 层的坐标）和要挪的兄弟（id、新中心，各在自己那层的坐标里）。
#[derive(Clone, Debug, PartialEq)]
pub struct Room {
    pub pos: [f64; 2],
    pub moves: Vec<(Id, [f64; 2])>,
}

/// 往第 0 层放一个 `size` 大的东西，想放在 `near` 附近。
pub fn room(levels: &[Level], size: [f64; 2], near: [f64; 2], gap: f64, busy: &HashSet<Id>) -> Room {
    let l0 = &levels[0];
    let taken: Vec<Rect> = l0.sibs.iter().map(|s| s.1).collect();
    // 第 1 步：根空间没有边，一定放得下；框里只认框身以内。
    if let Some(pos) = free_spot_in(near, size, &taken, gap, l0.frame.map(|c| c.body)) {
        return Room { pos, moves: Vec::new() };
    }
    // 第 2 步：往外层最空的一边长；放在框身这一边的外面。
    let c = l0.frame.expect("没有框的空间一定有空处");
    let side = emptiest(&c, levels.get(1));
    let (a, sign) = SIDES[side];
    let b = 1 - a;
    let edge = c.body.c[a] + sign * c.body.s[a] / 2.0;
    let mut pos = [0.0; 2];
    pos[a] = edge + sign * size[a] / 2.0;
    let slack = (c.body.s[b] - size[b]) / 2.0;
    pos[b] = if slack <= 0.0 { c.body.c[b] } else { near[b].clamp(c.body.c[b] - slack, c.body.c[b] + slack) };
    let item = Rect { c: pos, s: size };
    // 第 3 步：框长大后的样子，压到的兄弟往外推，一层层到根。
    let grown = grow(&c, &need(&c, [item]));
    let mut moves = Vec::new();
    spread(levels, 1, c.id, grown, gap, busy, &mut moves);
    Room { pos, moves }
}

/// 第 `from` 层里 `id` 这一块（矩形已变成 `rect`）压到了兄弟：把兄弟推开，层层往外。返回要挪的（id、新中心）。
/// "让开"钮从第 0 层（压着兄弟的那块区域所在的空间）起算。
pub fn make_room(levels: &[Level], from: usize, id: Id, gap: f64, busy: &HashSet<Id>) -> Vec<(Id, [f64; 2])> {
    let Some(rect) = levels.get(from).and_then(|l| l.sibs.iter().find(|s| s.0 == id)).map(|s| s.1) else { return Vec::new() };
    let mut moves = Vec::new();
    spread(levels, from, id, rect, gap, busy, &mut moves);
    moves
}

/// `id` 压到了第 0 层的兄弟吗（"让开"钮出不出）。
pub fn crowds(level: &Level, id: Id) -> bool {
    let Some(me) = level.sibs.iter().find(|s| s.0 == id).map(|s| s.1) else { return false };
    level.sibs.iter().any(|s| s.0 != id && me.overlaps(&s.1, 0.0))
}

/// 层 `k` 起：`id` 这一块现在是 `rect`，推开同层兄弟；这一层的框因此长大，就拿长大后的框去推再外一层。
fn spread(levels: &[Level], mut k: usize, mut id: Id, mut rect: Rect, gap: f64, busy: &HashSet<Id>, out: &mut Vec<(Id, [f64; 2])>) {
    while let Some(l) = levels.get(k) {
        let others: Vec<(Id, Rect)> = l.sibs.iter().filter(|s| s.0 != id).copied().collect();
        let pushed = push_out(rect, &others, gap, busy);
        out.extend(pushed.iter().copied());
        let Some(c) = l.frame else { return };
        let moved = |s: &(Id, Rect)| pushed.iter().find(|p| p.0 == s.0).map_or(s.1, |p| Rect { c: p.1, ..s.1 });
        let now = need(&c, others.iter().map(moved).chain([rect]));
        if same(&now, &c.body) {
            return;
        }
        (id, rect, k) = (c.id, grow(&c, &now), k + 1);
    }
}

/// 把压到 `fixed` 的兄弟往外推，正好让开 `gap`：先推近的，被推的再去压远的，所以远的跟着让（相对先后不变）。
/// 往哪边推：压进去最浅的那条轴上，朝它远离的那一边。`busy` 里的不推。没压到 `fixed` 也没被推过来的压到的，一个不动
/// （兄弟之间原来就互相压着的，照旧压着）。
fn push_out(fixed: Rect, others: &[(Id, Rect)], gap: f64, busy: &HashSet<Id>) -> Vec<(Id, [f64; 2])> {
    let mut order: Vec<(Id, Rect)> = others.to_vec();
    order.sort_by(|a, b| dist(a.1.c, fixed.c).total_cmp(&dist(b.1.c, fixed.c)).then(a.0.cmp(&b.0)));
    let mut placed = vec![fixed];
    let mut out = Vec::new();
    for (id, mut r) in order {
        let start = r.c;
        while !busy.contains(&id)
            && let Some(p) = placed.iter().find(|p| p.overlaps(&r, gap))
        {
            let depth = |a: usize| (p.s[a] + r.s[a]) / 2.0 + gap - (r.c[a] - p.c[a]).abs();
            let a = if depth(0) <= depth(1) { 0 } else { 1 };
            let sign = if r.c[a] >= p.c[a] { 1.0 } else { -1.0 };
            r.c[a] = p.c[a] + sign * ((p.s[a] + r.s[a]) / 2.0 + gap);
        }
        if r.c != start {
            out.push((id, r.c));
            placed.push(r);
        }
    }
    out
}

fn dist(a: [f64; 2], b: [f64; 2]) -> f64 {
    (a[0] - b[0]).hypot(a[1] - b[1])
}

/// 框身要装下 `items`（各向外留框自己的 `pad`）时的样子：不小于原来的框身，只往外长。
/// 框身是框的局部单位，留白是外层单位，所以除以 `scale`（和 `space.rs measure` 一样）。
fn need(c: &Container, items: impl IntoIterator<Item = Rect>) -> Rect {
    let (body, gap) = (&c.body, c.pad / c.scale);
    let (mut lo, mut hi) = ([0, 1].map(|a| body.c[a] - body.s[a] / 2.0), [0, 1].map(|a| body.c[a] + body.s[a] / 2.0));
    for r in items {
        for a in 0..2 {
            lo[a] = lo[a].min(r.c[a] - r.s[a] / 2.0 - gap);
            hi[a] = hi[a].max(r.c[a] + r.s[a] / 2.0 + gap);
        }
    }
    Rect { c: [0, 1].map(|a| (lo[a] + hi[a]) / 2.0), s: [0, 1].map(|a| hi[a] - lo[a]) }
}

/// 两个框身算不算没变：浮点误差（1e-13 级）不当成长大，免得撤销栈里出现凭空的挪动。
fn same(a: &Rect, b: &Rect) -> bool {
    (0..2).all(|i| (a.c[i] - b.c[i]).abs() < 1e-6 && (a.s[i] - b.s[i]).abs() < 1e-6)
}

/// 框身从 `c.body` 长成 `now` 后整个框在外层空间里的样子：每条边外移 (长出的量 × 比例)，顶边还加名字版面多出的高。
fn grow(c: &Container, now: &Rect) -> Rect {
    let edge = |r: &Rect, a: usize, s: f64| r.c[a] + s * r.s[a] / 2.0;
    let (mut lo, mut hi) = ([0, 1].map(|a| edge(&c.rect, a, -1.0)), [0, 1].map(|a| edge(&c.rect, a, 1.0)));
    for a in 0..2 {
        lo[a] -= (edge(&c.body, a, -1.0) - edge(now, a, -1.0)) * c.scale;
        hi[a] += (edge(now, a, 1.0) - edge(&c.body, a, 1.0)) * c.scale;
    }
    // 名字版面在框身上面：框身短边变了它的高也变，顶边再往上多挪这么多。
    let band = |b: &Rect| c.g.band(b.s.map(|v| v * c.scale));
    lo[1] -= band(now) - band(&c.body);
    Rect { c: [0, 1].map(|a| (lo[a] + hi[a]) / 2.0), s: [0, 1].map(|a| hi[a] - lo[a]) }
}

/// 四边：(轴, 方向)，右、下、左、上（一样空时取在前的）。
const SIDES: [(usize, f64); 4] = [(0, 1.0), (1, 1.0), (0, -1.0), (1, -1.0)];

/// 往哪边长：框外四边到最近兄弟的空隙，取最空的（没有兄弟挡着算无限空；一样空取右、下、左、上的先后）。
fn emptiest(c: &Container, outer: Option<&Level>) -> usize {
    let gap = |side: usize| {
        let (a, sign) = SIDES[side];
        let b = 1 - a;
        let edge = c.rect.c[a] + sign * c.rect.s[a] / 2.0;
        outer
            .into_iter()
            .flat_map(|l| l.sibs.iter())
            .filter(|s| s.0 != c.id && (s.1.c[b] - c.rect.c[b]).abs() < (s.1.s[b] + c.rect.s[b]) / 2.0)
            .map(|s| (s.1.c[a] - sign * s.1.s[a] / 2.0 - edge) * sign)
            .filter(|d| *d >= 0.0)
            .fold(f64::INFINITY, f64::min)
    };
    (0..4).fold((0, f64::NEG_INFINITY), |best, s| if gap(s) > best.1 { (s, gap(s)) } else { best }).0
}

#[cfg(test)]
mod tests {
    use super::*;

    fn id(n: u8) -> Id {
        Id(n as u128)
    }
    fn r(x: f64, y: f64, w: f64, h: f64) -> Rect {
        Rect { c: [x, y], s: [w, h] }
    }
    fn root(sibs: &[(u8, Rect)]) -> Level {
        Level { sibs: sibs.iter().map(|&(n, r)| (id(n), r)).collect(), frame: None }
    }
    /// 一块框（id 9）：整个框 `rect`、框身和它一样大、比例 1。
    fn framed(kids: &[(u8, Rect)], rect: Rect) -> Level {
        Level { sibs: kids.iter().map(|&(n, r)| (id(n), r)).collect(), frame: Some(Container { id: id(9), rect, body: rect, scale: 1.0, pad: 10.0, g: FLAT }) }
    }
    /// 没有名字版面的几何（老测试只看框身）。
    const FLAT: Geometry = Geometry { slot: [100.0, 80.0], scale: 1.0, pad: 10.0, pads: [1.0, 1.0], title_band: 0.0, title_max: 10.0 };
    const NONE: fn() -> HashSet<Id> = HashSet::new;

    #[test]
    fn free_space_inside_container_is_used() {
        // 框身 200 × 100，里面一张卡占左半：右半有空处，放那里，不挪别人，也不长。
        let lv = [framed(&[(1, r(-50.0, 0.0, 100.0, 100.0))], r(0.0, 0.0, 200.0, 100.0)), root(&[(2, r(0.0, 0.0, 200.0, 100.0))])];
        let got = room(&lv, [40.0, 90.0], [-50.0, 0.0], 5.0, &NONE());
        assert!(got.moves.is_empty());
        assert!(got.pos[0] - 20.0 >= 5.0 && got.pos[0] + 20.0 <= 100.0);
    }

    #[test]
    fn grows_toward_emptiest_side() {
        // 框身满了；左边 30 外有兄弟，右边 500 外有兄弟，上下没有：上下无限空，取下（先于上）。
        let me = r(0.0, 0.0, 100.0, 100.0);
        let mut lv = [framed(&[(1, me)], me), root(&[(9, me), (3, r(-110.0, 0.0, 100.0, 100.0)), (4, r(610.0, 0.0, 100.0, 100.0))])];
        lv[0].frame.as_mut().unwrap().pad = 5.0;
        let got = room(&lv, [100.0, 100.0], [0.0, 0.0], 5.0, &NONE());
        assert_eq!(got.pos, [0.0, 100.0]);
        // 往下长，下面没有兄弟：谁也不挪。
        assert!(got.moves.is_empty());
        // 下面也被挡住时，改去最空的右边（左 10，右 500，下 20）。
        let mut lv = [framed(&[(1, me)], me), root(&[(9, me), (3, r(-110.0, 0.0, 100.0, 100.0)), (4, r(610.0, 0.0, 100.0, 100.0)), (5, r(0.0, 170.0, 100.0, 100.0)), (6, r(0.0, -170.0, 100.0, 100.0))])];
        lv[0].frame.as_mut().unwrap().pad = 5.0;
        assert_eq!(room(&lv, [100.0, 100.0], [0.0, 0.0], 5.0, &NONE()).pos, [100.0, 0.0]);
    }

    #[test]
    fn cascade_push_keeps_order() {
        // 框往右长 100 压到 3，3 推到 4 上，4 再往外：三者先后不变，各只多挪刚好的量。
        let me = r(0.0, 0.0, 100.0, 100.0);
        // 上、下、左各隔 25，右边隔 40 是最空的（后面还有 4）。
        let lv = [framed(&[(1, me)], me), root(&[(9, me), (3, r(140.0, 0.0, 100.0, 100.0)), (4, r(250.0, 0.0, 100.0, 100.0)), (5, r(700.0, 0.0, 100.0, 100.0)), (6, r(0.0, 125.0, 100.0, 100.0)), (7, r(0.0, -125.0, 100.0, 100.0)), (8, r(-125.0, 0.0, 100.0, 100.0))])];
        let got = room(&lv, [100.0, 100.0], [0.0, 0.0], 10.0, &NONE());
        // 往右长：新卡 [100, 0]，框身变 [-50, 160]（含 10 的留白），框外沿到 160；3 贴到 160 + 10 之外。
        assert_eq!(got.pos, [100.0, 0.0]);
        let at = |n| got.moves.iter().find(|m| m.0 == id(n)).map(|m| m.1[0]);
        assert_eq!(at(3), Some(220.0));
        assert_eq!(at(4), Some(330.0));
        assert_eq!(at(5), None);
        assert_eq!(at(6), None);
    }

    #[test]
    fn busy_is_not_pushed() {
        let me = r(0.0, 0.0, 100.0, 100.0);
        let lv = [framed(&[(1, me)], me), root(&[(9, me), (3, r(120.0, 0.0, 100.0, 100.0))])];
        let busy: HashSet<Id> = [id(3)].into();
        assert!(room(&lv, [100.0, 100.0], [0.0, 0.0], 10.0, &busy).moves.is_empty());
    }

    #[test]
    fn growth_reaches_outer_space() {
        // 里层框 9 在外层框 8 的框身里，右边紧贴外框边；9 往右长，外框 8 跟着长，再把根空间里 8 右边的兄弟推开。
        let inner = r(0.0, 0.0, 100.0, 100.0);
        let outer_rect = r(0.0, 0.0, 120.0, 120.0);
        let lv = [
            framed(&[(1, inner)], inner),
            Level { sibs: vec![(id(9), inner)], frame: Some(Container { id: id(8), rect: outer_rect, body: outer_rect, scale: 1.0, pad: 10.0, g: FLAT }) },
            root(&[(8, outer_rect), (7, r(150.0, 0.0, 100.0, 100.0))]),
        ];
        let got = room(&lv, [100.0, 100.0], [0.0, 0.0], 10.0, &NONE());
        assert_eq!(got.pos, [100.0, 0.0]);
        assert!(got.moves.iter().any(|m| m.0 == id(7) && m.1[0] > 150.0));
    }

    #[test]
    fn make_room_pushes_overlapping_siblings_out() {
        let lv = [root(&[(1, r(0.0, 0.0, 100.0, 100.0)), (2, r(60.0, 0.0, 100.0, 100.0))])];
        assert!(crowds(&lv[0], id(1)));
        assert_eq!(make_room(&lv, 0, id(1), 10.0, &NONE()), vec![(id(2), [110.0, 0.0])]);
        assert!(!crowds(&root(&[(1, r(0.0, 0.0, 100.0, 100.0)), (2, r(110.0, 0.0, 100.0, 100.0))]), id(1)));
    }

    #[test]
    fn strip_growth_pushes_sibling_above() {
        // 根空间里一块满的框：框身 300 × 700、名字版面 30；右边放 260 × 240 的卡，框身变宽，版面跟着变高、顶边上移，
        // 正上方隔 10 的兄弟也得让。
        let g = Geometry { title_band: 0.1, ..FLAT };
        let body = r(0.0, 0.0, 300.0, 700.0);
        let rect = r(0.0, -15.0, 300.0, 730.0);
        let c = Container { id: id(9), rect, body, scale: 1.0, pad: 5.0, g };
        let top = -15.0 - 365.0;
        let above = r(0.0, top - 10.0 - 50.0, 100.0, 100.0);
        let kid = r(0.0, 0.0, 300.0, 700.0);
        let lv = [Level { sibs: vec![(id(1), kid)], frame: Some(c) }, root(&[(9, rect), (2, above)])];
        let got = room(&lv, [260.0, 240.0], [0.0, 0.0], 10.0, &NONE());
        // 框身宽 300 + (260 + 5 + 5 - 150 + 150)…按公式：右端 150 + 260 + 5，左端 -150 → 565；版面 56.5，比原来高 26.5。
        let new_top = top - 26.5;
        let at = got.moves.iter().find(|m| m.0 == id(2)).expect("上面的兄弟要让");
        assert!(at.1[1] + 50.0 <= new_top - 10.0 + 1e-9, "兄弟底边 {} 压到了新顶边 {}", at.1[1] + 50.0, new_top);
    }

    #[test]
    fn tight_pad_frame_needs_no_growth() {
        // 框自己的留白 2 比全局 gap 10 紧：里面的卡离框身边正好 2，什么也没长，不该推外面的兄弟。
        let body = r(0.0, 0.0, 104.0, 104.0);
        let c = Container { id: id(9), rect: body, body, scale: 1.0, pad: 2.0, g: FLAT };
        let lv = [Level { sibs: vec![(id(1), r(0.0, 0.0, 100.0, 100.0))], frame: Some(c) }, root(&[(9, body), (7, r(115.0, 0.0, 100.0, 100.0))])];
        assert!(make_room(&lv, 0, id(1), 10.0, &NONE()).is_empty());
    }
}
