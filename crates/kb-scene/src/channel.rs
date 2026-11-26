//! 关系线、合并线在同一空间的兄弟之间怎么绕开别的纸（规则，不画；design/space.md 规则 4、design/recursive-expand.md 第 4 节）。
//! 后台 `connect` 里每条线算一次，存成局部坐标的横竖折线；画的时候 route.rs 把两头接到这一帧的矩形上。
//! 做法是正交连线避障（Wybrow、Marriott、Stuckey，"Orthogonal Connector Routing"，Graph Drawing 2009；libavoid）的简化版：
//! 1. 稀疏网格：障碍（同空间别的纸和两头自己，各向外让出 clear）的四条边、两头出线点所在的横竖线交出网格；
//! 2. A*：代价 = 长度 + 每拐一次 turn（libavoid 的拐弯罚分），不许掉头，从面向另一头那条边的中点出发；
//! 3. 并排（libavoid 的 nudging 简化）：每段先挪到它所在空隙的正中，同一空隙里重叠的几段再按 lane 并排排开，
//!    先后看这段两头各从哪一侧拐进来（`order`）。
//! 换了代表的线在展开的框里那一小段也在这里算（`enter`）：从框边上的接点出发，绕开框里别的纸到代表那张卡。
//!
//! 没做 libavoid 的：按交叉最少全局排并排的先后（这里只看每段两头，稳定就够）、一端多个候选出线点、框里那一小段的并排。
//! shortcut: 快照一变所有空间全部重算（A* 暂存共用一份，不再每条线分配）；只重算矩形变了的空间要先有"哪些空间变了"，
//! 后台重建慢到看得出时再做。

use std::{cmp::Reverse, collections::BinaryHeap};

use crate::{
    draw::{Point, Rect, centre, union},
    route,
};

/// a、b 之间绕开障碍的折线（局部坐标，起点在 a 的边上、终点在 b 的边上）。两个矩形叠着返回 None。
/// `near(r)` 给落在矩形 r 里的同空间别的纸（不含 a、b）。主题 `[edge]` 的 clear、turn、crowd（见 default.toml）。
/// 两张纸挨得比两份 clear 还近、范围里的纸多过 crowd 张（网格太大，后台算不起）、或被围死找不到路时，
/// 直接走 `route::elbow`（压在纸下，同没有障碍时一样）。
/// `scratch` 是 A* 的暂存，一次重建里所有线共用。
pub fn route(a: Rect, b: Rect, e: &Avoid, scratch: &mut Scratch, near: impl Fn(Rect) -> Vec<Rect>) -> Option<Vec<Point>> {
    let k = route::facing(a, b)? as usize;
    let mut na = [0.0; 2];
    na[k] = (centre(b)[k] - centre(a)[k]).signum();
    let nb = [-na[0], -na[1]];
    let (pa, pb) = (port(a, na), port(b, nb));
    let direct = || route::elbow(a, b, e.clear, 0.0);
    if (pb[k] - pa[k]) * na[k] <= 2.0 * e.clear {
        return direct();
    }
    around((a, pa, na), (b, pb, nb), e, scratch, near).or_else(direct)
}

/// 换了代表的线在展开的框里那一小段（框里的局部坐标）：从框边上的接点 p 出发，先朝 n（往框里）走，
/// 绕开框里别的纸到 b 面向 p 的那条边的中点。`near` 同 `route`（不含 b）。返回 None 时画的时候从框边拐两下接到卡上
/// （route.rs `dock`，压在纸下），同没有这一段时一样：两头离得太近、太挤、被围死，或者出发、到达前那一点离别的纸不到 clear——
/// 框里的卡排得比两份 clear 还紧（同 `route` 两张纸挨得太近时直连），硬绕会兜着卡转一圈从背面进去，比压在纸下还乱。
pub fn enter(p: Point, n: Point, b: Rect, e: &Avoid, scratch: &mut Scratch, near: impl Fn(Rect) -> Vec<Rect>) -> Option<Vec<Point>> {
    let a = [p[0], p[1], p[0], p[1]];
    let k = route::facing(a, b)? as usize;
    let mut nb = [0.0; 2];
    nb[k] = (p[k] - centre(b)[k]).signum();
    let pb = port(b, nb);
    let (s, t) = (step(p, n, e.clear), step(pb, nb, e.clear));
    let inside = |r: Rect, q: Point| r[0] < q[0] && q[0] < r[2] && r[1] < q[1] && q[1] < r[3];
    let crowded = |q: Point| !near(grow([q[0], q[1], q[0], q[1]], e.clear)).is_empty();
    if inside(grow(b, e.clear), s) || inside(grow(a, e.clear), t) || crowded(s) || crowded(t) {
        return None;
    }
    around((a, p, n), (b, pb, nb), e, scratch, near)
}

/// 绕开别的纸的那几项主题数（`[edge]` 的 clear、turn、crowd）。
pub struct Avoid {
    pub clear: f32,
    pub turn: f32,
    pub crowd: f32,
}

/// 从 a 的出线点 pa（往外法向 na）到 b 的出线点 pb（往外法向 nb）绕开障碍的折线；太挤（范围里的纸多过 crowd 张）或被围死是 None。
fn around((a, pa, na): (Rect, Point, Point), (b, pb, nb): (Rect, Point, Point), e: &Avoid, scratch: &mut Scratch, near: impl Fn(Rect) -> Vec<Rect>) -> Option<Vec<Point>> {
    let (s, t) = (step(pa, na, e.clear), step(pb, nb, e.clear));
    // 查两次：先找夹在两头之间的纸，再把范围扩到这些纸外面一圈（路可能从它们外侧绕），范围里的纸都算障碍。
    let ends = union(a, b);
    let reach = grow(near(grow(ends, e.clear)).into_iter().fold(ends, union), 2.0 * e.clear);
    let mut walls: Vec<Rect> = near(reach).into_iter().map(|r| grow(r, e.clear)).collect();
    if walls.len() as f32 > e.crowd {
        return None;
    }
    walls.extend([grow(a, e.clear), grow(b, e.clear)]);
    let grid = Grid::new(reach, &walls, [s, t]);
    let mid = grid.search(s, t, dir(na), dir([-nb[0], -nb[1]]), e.turn, scratch)?;
    Some(route::simplify(std::iter::once(pa).chain(mid).chain([pb])))
}

fn step(p: Point, n: Point, d: f32) -> Point {
    [p[0] + n[0] * d, p[1] + n[1] * d]
}

/// 一个空间的线都算完后一起排：先横段（挪 y）再竖段（挪 x）。`ends` 是每条线两头的矩形，接在卡边上的头尾两段只在那条边的范围里挪；
/// `near(r)` 给落在 r 里的同空间全部的纸（含两头）。同一空隙里的先后按线的先后，快照不变就不变。
pub fn nudge(routes: &mut [Vec<Point>], ends: &[(Rect, Rect)], lane: f32, near: impl Fn(Rect) -> Vec<Rect>) {
    for k in [0, 1] {
        let o = 1 - k;
        // 先各段挪到空隙正中，再拉直：隔一段的两段平行（中间夹一小段拐弯），一段挪到另一段的位置还在自己的空隙里，就挪过去，中间那一小段没了。
        // 一次拉直成功就跳过下一对：它的前一段刚挪过，再拿它去对齐后一段会把这次对好的又打歪。
        let mut segs = segments(routes, ends, k, lane, &near, true);
        let mut i = 1;
        while i < segs.len() {
            let (x, y) = (&segs[i - 1], &segs[i]);
            let inside = |s: &Seg, v: f32| s.room[0] <= v && v <= s.room[1];
            let to = if x.r != y.r || x.j + 2 != y.j {
                None
            } else if inside(x, y.at) {
                Some((i - 1, y.at))
            } else if inside(y, x.at) {
                Some((i, x.at))
            } else {
                None
            };
            if let Some((m, at)) = to {
                segs[m].at = at;
                i += 1;
            }
            i += 1;
        }
        place(routes, &segs, o);
        // 拉直后合成一段的重新取，再并排。
        let mut segs = segments(routes, ends, k, lane, &near, false);
        segs.sort_by(|x, y| x.at.total_cmp(&y.at));
        let mut i = 0;
        while i < segs.len() {
            // 一组：位置差不到一条 lane、范围重叠、能挪的空隙也有公共部分的几段。空隙不相交的（比如各夹在两张不重叠的卡边上的端段）
            // 排不进同一个空隙，不并成一组，否则公共空隙是反的，整组会被压到一处、甚至挪出卡边。
            let (mut e, mut span, mut room) = (i + 1, segs[i].span, segs[i].room);
            while e < segs.len()
                && segs[e].at - segs[i].at < lane
                && segs[e].span[0] < span[1]
                && segs[e].span[1] > span[0]
                && segs[e].room[0] <= room[1]
                && segs[e].room[1] >= room[0]
            {
                span = [span[0].min(segs[e].span[0]), span[1].max(segs[e].span[1])];
                room = [room[0].max(segs[e].room[0]), room[1].min(segs[e].room[1])];
                e += 1;
            }
            let group = &mut segs[i..e];
            group.sort_by(|x, y| x.key[0].total_cmp(&y.key[0]).then(x.key[1].total_cmp(&y.key[1])).then((x.r, x.j).cmp(&(y.r, y.j))));
            let n = group.len() as f32;
            let step = lane.min((room[1] - room[0]).max(0.0) / (n + 1.0));
            // 以各段的平均为中排开，整组还得在共同的空隙里。
            let half = step * (n - 1.0) / 2.0;
            let mid = group.iter().map(|s| s.at).sum::<f32>() / n;
            let mid = if room[0] + half <= room[1] - half { mid.clamp(room[0] + half, room[1] - half) } else { mid };
            for (m, s) in group.iter_mut().enumerate() {
                s.at = mid + (m as f32 - (n - 1.0) / 2.0) * step;
            }
            i = e;
        }
        place(routes, &segs, o);
    }
}

/// 沿轴 k 走的各段和它们能挪的空隙；centre 时 at 取空隙正中，否则取现在的位置。
fn segments(routes: &[Vec<Point>], ends: &[(Rect, Rect)], k: usize, lane: f32, near: &impl Fn(Rect) -> Vec<Rect>, centre: bool) -> Vec<Seg> {
    let o = 1 - k;
    let mut segs = Vec::new();
    for (r, pts) in routes.iter().enumerate() {
        let last = pts.len() - 2;
        for (j, w) in pts.windows(2).enumerate() {
            let (p, q) = (w[0], w[1]);
            if p[o] != q[o] || p[k] == q[k] {
                continue;
            }
            let (lo, hi) = (p[k].min(q[k]), p[k].max(q[k]));
            let mut room = free(near, k, p[o], lo, hi, (hi - lo).max(4.0 * lane));
            // 接在卡边上的头尾两段只在那条边的范围里挪（不然线头离开了卡）。
            for (end, rect) in [(0, ends[r].0), (last, ends[r].1)] {
                if j == end {
                    room = [room[0].max(rect[o]), room[1].min(rect[o + 2])];
                }
            }
            segs.push(Seg { r, j, at: if centre { middle(room, p[o]) } else { p[o] }, span: [lo, hi], room, key: order(pts, j, k) });
        }
    }
    segs
}

/// 把各段的新位置写回折线，再去掉挪出来的零长段和三点一线。
fn place(routes: &mut [Vec<Point>], segs: &[Seg], o: usize) {
    for s in segs {
        routes[s.r][s.j][o] = s.at;
        routes[s.r][s.j + 1][o] = s.at;
    }
    for r in routes.iter_mut() {
        *r = route::simplify(r.drain(..));
    }
}

/// 一段：第 r 条线的第 j 段，此刻在 at（垂直于走向的坐标），沿走向占 span，能挪的空隙 room。
struct Seg {
    r: usize,
    j: usize,
    at: f32,
    span: [f32; 2],
    room: [f32; 2],
    /// 并排的先后（`order`）。
    key: [f32; 2],
}

/// 并排时第 r 条线第 j 段（沿轴 k）排在哪：两头各看从哪一侧拐进来，两头的分数相加（接在卡上的线头那一端没有拐弯，不算）。
/// 先按侧：两头都从上面拐进来的排最上，一头从上面、一头是线头的其次，一上一下的居中（各自分开的线不交叉）；
/// 同一侧拐进来的几条，拐弯外侧的排外侧（两条线一起右拐向下：上面那条的竖段在右边），拐角也不交叉。
/// 两头的要求相反（一上一下、互相套着）时怎么排都要交叉一次，按和排，稳定就够。
fn order(pts: &[Point], j: usize, k: usize) -> [f32; 2] {
    let o = 1 - k;
    let sign = |v: f32| if v > 0.0 { 1.0 } else if v < 0.0 { -1.0 } else { 0.0 };
    // 一端：拐过来的那一点 a、拐点 b、这段的另一头 c。
    let end = |a: Option<&Point>, b: Point, c: Point| {
        a.map_or([0.0; 2], |a| {
            let side = sign(a[o] - b[o]);
            [side, side * sign(c[k] - b[k]) * b[k]]
        })
    };
    let (x, y) = (end(j.checked_sub(1).map(|i| &pts[i]), pts[j], pts[j + 1]), end(pts.get(j + 2), pts[j + 1], pts[j]));
    [x[0] + y[0], x[1] + y[1]]
}

/// 沿轴 k 走、垂直坐标 at、从 lo 到 hi 的一段两侧最近的纸之间的空隙；哪侧在 reach 以内没有纸就是无穷。
/// shortcut: 只看两侧各 reach（段长，至少 4 条 lane）以内的纸，再远的不算夹住这段（不往那么宽的空隙正中挪）；
/// 一万张平铺时整条查过去占了重建的大半。
fn free(near: &impl Fn(Rect) -> Vec<Rect>, k: usize, at: f32, lo: f32, hi: f32, reach: f32) -> [f32; 2] {
    let o = 1 - k;
    let mut q = [0.0; 4];
    (q[k], q[k + 2], q[o], q[o + 2]) = (lo, hi, at - reach, at + reach);
    near(q).into_iter().filter(|w| w[k] < hi && w[k + 2] > lo).fold([f32::NEG_INFINITY, f32::INFINITY], |r, w| {
        if w[o + 2] <= at {
            [r[0].max(w[o + 2]), r[1]]
        } else if w[o] >= at {
            [r[0], r[1].min(w[o])]
        } else {
            r
        }
    })
}

/// 空隙的正中；有一侧没有纸时不挪（at 就是正中）。
fn middle(room: [f32; 2], at: f32) -> f32 {
    if room[0].is_finite() && room[1].is_finite() { (room[0] + room[1]) / 2.0 } else { at }
}

/// 稀疏网格：横竖两组坐标，和每个格子是不是落在障碍里。
struct Grid {
    xs: Vec<f32>,
    ys: Vec<f32>,
    blocked: Vec<bool>,
}

impl Grid {
    fn new(reach: Rect, walls: &[Rect], pts: [Point; 2]) -> Grid {
        let axis = |k: usize| {
            let mut v: Vec<f32> = walls.iter().flat_map(|w| [w[k], w[k + 2]]).chain(pts.iter().map(|p| p[k])).filter(|&x| x > reach[k] && x < reach[k + 2]).chain([reach[k], reach[k + 2]]).collect();
            v.sort_by(f32::total_cmp);
            v.dedup();
            v
        };
        let (xs, ys) = (axis(0), axis(1));
        let w = xs.len() - 1;
        let mut blocked = vec![false; w * (ys.len() - 1)];
        // 障碍的边都在坐标里：它盖住的格子是两头坐标之间的那一整块。
        let span = |v: &[f32], lo: f32, hi: f32| v.partition_point(|&x| x < lo)..v.partition_point(|&x| x <= hi).saturating_sub(1);
        for r in walls {
            for j in span(&ys, r[1], r[3]) {
                for i in span(&xs, r[0], r[2]) {
                    blocked[j * w + i] = true;
                }
            }
        }
        Grid { xs, ys, blocked }
    }

    /// 格子 (i, j) 堵没堵；越出网格的格子不存在。
    fn cell(&self, i: isize, j: isize) -> Option<bool> {
        let w = self.xs.len() as isize - 1;
        (i >= 0 && j >= 0 && i < w && j < self.ys.len() as isize - 1).then(|| self.blocked[(j * w + i) as usize])
    }

    /// 从网格点 v 往方向 d 走到下一个网格点；两侧的格子都堵着（这一步在障碍里面）就走不了。网格边上只有一侧，按那一侧算。
    fn next(&self, v: usize, d: usize) -> Option<usize> {
        let nx = self.xs.len();
        let (i, j) = ((v % nx) as isize, (v / nx) as isize);
        let ((di, dj), sides) = match d {
            0 => ((1, 0), [(i, j - 1), (i, j)]),
            1 => ((-1, 0), [(i - 1, j - 1), (i - 1, j)]),
            2 => ((0, 1), [(i - 1, j), (i, j)]),
            _ => ((0, -1), [(i - 1, j - 1), (i, j - 1)]),
        };
        let (u, w) = (i + di, j + dj);
        if u < 0 || w < 0 || u >= nx as isize || w >= self.ys.len() as isize {
            return None;
        }
        let shut = match (self.cell(sides[0].0, sides[0].1), self.cell(sides[1].0, sides[1].1)) {
            (Some(x), Some(y)) => x && y,
            (Some(x), None) | (None, Some(x)) => x,
            (None, None) => false,
        };
        (!shut).then_some(w as usize * nx + u as usize)
    }

    fn point(&self, v: usize) -> Point {
        let nx = self.xs.len();
        [self.xs[v % nx], self.ys[v / nx]]
    }

    /// s 出发时朝 d0、到 t 时朝 d1（再往前就是终点那条边）的最便宜的路，返回经过的网格点（含 s、t）。
    /// 状态是（网格点，来的方向）；到 t 之后再进一个虚的终点，方向不对加一次拐弯，这样到达方向也算进最优。
    fn search(&self, s: Point, t: Point, d0: usize, d1: usize, turn: f32, scratch: &mut Scratch) -> Option<Vec<Point>> {
        let nx = self.xs.len();
        let at = |p: Point| self.ys.partition_point(|&y| y < p[1]) * nx + self.xs.partition_point(|&x| x < p[0]);
        let (start, goal) = (at(s), at(t));
        let end = nx * self.ys.len() * 4;
        scratch.reset(end + 1);
        let Scratch { cost, prev, seen, shut, epoch, heap } = scratch;
        let epoch = *epoch;
        // 曼哈顿距离：不会高估，A* 第一次取出的就是最优。非负 f32 的位模式和大小同序，直接当堆的键。
        let h = |v: usize| {
            let p = self.point(v);
            (p[0] - t[0]).abs() + (p[1] - t[1]).abs()
        };
        let first = start * 4 + d0;
        (cost[first], prev[first], seen[first]) = (0.0, usize::MAX, epoch);
        heap.push(Reverse((h(start).to_bits(), first)));
        while let Some(Reverse((_, st))) = heap.pop() {
            if st == end {
                break;
            }
            if std::mem::replace(&mut shut[st], epoch) == epoch {
                continue;
            }
            let (v, d, g) = (st / 4, st % 4, cost[st]);
            let mut relax = |to: usize, c: f32, f: f32| {
                if seen[to] != epoch || c < cost[to] {
                    (cost[to], prev[to], seen[to]) = (c, st, epoch);
                    heap.push(Reverse((f.to_bits(), to)));
                }
            };
            if v == goal {
                let c = g + if d == d1 { 0.0 } else { turn };
                relax(end, c, c);
            }
            for nd in (0..4).filter(|&nd| nd != d ^ 1) {
                let Some(u) = self.next(v, nd) else { continue };
                let (p, q) = (self.point(v), self.point(u));
                let c = g + (q[0] - p[0]).abs() + (q[1] - p[1]).abs() + if nd == d { 0.0 } else { turn };
                relax(u * 4 + nd, c, c + h(u));
            }
        }
        if seen[end] != epoch {
            return None;
        }
        let mut path = Vec::new();
        let mut st = prev[end];
        while st != usize::MAX {
            path.push(self.point(st / 4));
            st = prev[st];
        }
        path.reverse();
        Some(path)
    }
}

/// A* 的暂存：一次后台重建里所有线共用，不每条线分配几 MB。
/// 不每次清零：按轮次记哪些格子这一轮碰过（seen）、取出过（shut），别的轮次留下的值当作没有。
#[derive(Default)]
pub struct Scratch {
    cost: Vec<f32>,
    prev: Vec<usize>,
    seen: Vec<u32>,
    shut: Vec<u32>,
    epoch: u32,
    heap: BinaryHeap<Reverse<(u32, usize)>>,
}

impl Scratch {
    /// 开新的一轮，状态数 n。
    fn reset(&mut self, n: usize) {
        if self.epoch == u32::MAX {
            // 轮次号用完一圈：清零重来，旧值不会被认成这一轮的。
            self.epoch = 0;
            self.seen.fill(0);
            self.shut.fill(0);
        }
        self.epoch += 1;
        if self.cost.len() < n {
            self.cost.resize(n, 0.0);
            self.prev.resize(n, 0);
            self.seen.resize(n, 0);
            self.shut.resize(n, 0);
        }
        self.heap.clear();
    }
}

/// 轴向单位向量 → 方向编号（0 +x、1 −x、2 +y、3 −y；和反方向只差最低一位）。
fn dir(n: Point) -> usize {
    match n {
        [x, _] if x > 0.0 => 0,
        [x, _] if x < 0.0 => 1,
        [_, y] if y > 0.0 => 2,
        _ => 3,
    }
}

/// 矩形外法向为 n 的那条边的中点。
fn port(r: Rect, n: Point) -> Point {
    let c = centre(r);
    [c[0] + n[0] * (r[2] - r[0]) / 2.0, c[1] + n[1] * (r[3] - r[1]) / 2.0]
}

fn grow(r: Rect, d: f32) -> Rect {
    [r[0] - d, r[1] - d, r[2] + d, r[3] + d]
}

#[cfg(test)]
mod tests {
    use super::*;

    /// 两张卡中间隔着一张：线不穿过中间那张，只走横竖。
    #[test]
    fn goes_around() {
        let (a, b, wall) = ([0., 0., 100., 60.], [400., 0., 500., 60.], [200., -40., 300., 100.]);
        let e = Avoid { clear: 10.0, turn: 40.0, crowd: 100.0 };
        let pts = route(a, b, &e, &mut Scratch::default(), |r| if r[0] < wall[2] && r[2] > wall[0] && r[1] < wall[3] && r[3] > wall[1] { vec![wall] } else { vec![] }).unwrap();
        assert_eq!((pts[0], pts[pts.len() - 1]), ([100.0, 30.0], [400.0, 30.0]));
        for w in pts.windows(2) {
            assert!(w[0][0] == w[1][0] || w[0][1] == w[1][1]);
            let mid = [(w[0][0] + w[1][0]) / 2.0, (w[0][1] + w[1][1]) / 2.0];
            assert!(!(mid[0] > wall[0] && mid[0] < wall[2] && mid[1] > wall[1] && mid[1] < wall[3]));
        }
    }
}
