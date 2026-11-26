//! 关系线、合并线在同一空间的兄弟之间怎么绕开别的纸（规则，不画；design/space.md 规则 4、design/recursive-expand.md 第 4 节）。
//! 后台 `connect` 里每条线算一次，存成局部坐标的横竖折线；画的时候 route.rs 把两头接到这一帧的矩形上。
//! 做法是正交连线避障（Wybrow、Marriott、Stuckey，"Orthogonal Connector Routing"，Graph Drawing 2009；libavoid）的简化版：
//! 1. 稀疏网格：障碍（同空间别的纸和两头自己，各向外让出 clear）的四条边、两头出线点所在的横竖线交出网格；
//! 2. A*：代价 = 长度 + 每拐一次 turn（libavoid 的拐弯罚分），不许掉头，从面向另一头那条边的中点出发；
//! 3. 并排（libavoid 的 nudging 简化）：每段先挪到它所在空隙的正中，同一空隙里重叠的几段再按 lane 并排排开。
//!
//! 没做 libavoid 的：按交叉最少排并排的先后（这里按线的先后，稳定就够）、一端多个候选出线点。

use std::{cmp::Reverse, collections::BinaryHeap};

use crate::{
    draw::{Point, Rect},
    route,
};

/// a、b 之间绕开障碍的折线（局部坐标，起点在 a 的边上、终点在 b 的边上）。两个矩形叠着返回 None。
/// `near(r)` 给落在矩形 r 里的同空间别的纸（不含 a、b）。主题 `[edge]` 的 clear、turn、crowd（见 default.toml）。
/// 两张纸挨得比两份 clear 还近、范围里的纸多过 crowd 张（网格太大，后台算不起）、或被围死找不到路时，
/// 直接走 `route::elbow`（压在纸下，同没有障碍时一样）。
pub fn route(a: Rect, b: Rect, clear: f32, turn: f32, crowd: f32, near: impl Fn(Rect) -> Vec<Rect>) -> Option<Vec<Point>> {
    let k = route::facing(a, b)? as usize;
    let mut na = [0.0; 2];
    na[k] = (centre(b)[k] - centre(a)[k]).signum();
    let nb = [-na[0], -na[1]];
    let (pa, pb) = (port(a, na), port(b, nb));
    let direct = || route::elbow(a, b, clear, 0.0);
    if (pb[k] - pa[k]) * na[k] <= 2.0 * clear {
        return direct();
    }
    let (s, t) = ([pa[0] + na[0] * clear, pa[1] + na[1] * clear], [pb[0] + nb[0] * clear, pb[1] + nb[1] * clear]);
    // 查两次：先找夹在两头之间的纸，再把范围扩到这些纸外面一圈（路可能从它们外侧绕），范围里的纸都算障碍。
    let ends = hull(a, b);
    let reach = grow(near(grow(ends, clear)).into_iter().fold(ends, hull), 2.0 * clear);
    let mut walls: Vec<Rect> = near(reach).into_iter().map(|r| grow(r, clear)).collect();
    if walls.len() as f32 > crowd {
        return direct();
    }
    walls.extend([grow(a, clear), grow(b, clear)]);
    let grid = Grid::new(reach, &walls, [s, t]);
    match grid.search(s, t, dir(na), dir([-nb[0], -nb[1]]), turn) {
        Some(mid) => Some(route::simplify(std::iter::once(pa).chain(mid).chain([pb]))),
        None => direct(),
    }
}

/// 一个空间的线都算完后一起排：先横段（挪 y）再竖段（挪 x）。`ends` 是每条线两头的矩形，接在卡边上的头尾两段只在那条边的范围里挪；
/// `near(r)` 给落在 r 里的同空间全部的纸（含两头）。同一空隙里的先后按线的先后，快照不变就不变。
pub fn nudge(routes: &mut [Vec<Point>], ends: &[(Rect, Rect)], lane: f32, near: impl Fn(Rect) -> Vec<Rect>) {
    for k in [0, 1] {
        let o = 1 - k;
        // 先各段挪到空隙正中，再拉直：隔一段的两段平行（中间夹一小段拐弯），一段挪到另一段的位置还在自己的空隙里，就挪过去，中间那一小段没了。
        let mut segs = segments(routes, ends, k, lane, &near, true);
        for i in 1..segs.len() {
            let (x, y) = (&segs[i - 1], &segs[i]);
            if x.r == y.r && x.j + 2 == y.j {
                let inside = |s: &Seg, v: f32| s.room[0] <= v && v <= s.room[1];
                if inside(x, y.at) {
                    segs[i - 1].at = y.at;
                } else if inside(y, x.at) {
                    segs[i].at = x.at;
                }
            }
        }
        place(routes, &segs, o);
        // 拉直后合成一段的重新取，再并排。
        let mut segs = segments(routes, ends, k, lane, &near, false);
        segs.sort_by(|x, y| x.at.total_cmp(&y.at));
        let mut i = 0;
        while i < segs.len() {
            // 一组：位置差不到一条 lane、范围又重叠的几段。
            let (mut e, mut span) = (i + 1, segs[i].span);
            while e < segs.len() && segs[e].at - segs[i].at < lane && segs[e].span[0] < span[1] && segs[e].span[1] > span[0] {
                span = [span[0].min(segs[e].span[0]), span[1].max(segs[e].span[1])];
                e += 1;
            }
            let group = &mut segs[i..e];
            group.sort_by(|x, y| x.key[0].total_cmp(&y.key[0]).then(x.key[1].total_cmp(&y.key[1])).then((x.r, x.j).cmp(&(y.r, y.j))));
            let room = group.iter().fold([f32::NEG_INFINITY, f32::INFINITY], |a, s| [a[0].max(s.room[0]), a[1].min(s.room[1])]);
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

/// 并排时第 r 条线第 j 段（沿轴 k）排在哪：看它从哪段拐过来（头一段看后一段，倒着看）。
/// 先按那一段在哪一侧：从上面拐进来的排上面（各自分开的线不交叉）；同一侧拐进来的几条，拐弯外侧的排外侧
/// （两条线一起右拐向下：上面那条的竖段在右边），拐角也不交叉。只有一段的线不分先后。
fn order(pts: &[Point], j: usize, k: usize) -> [f32; 2] {
    let o = 1 - k;
    let sign = |v: f32| if v > 0.0 { 1.0 } else if v < 0.0 { -1.0 } else { 0.0 };
    let (a, b, c) = match (j.checked_sub(1), pts.get(j + 2)) {
        (Some(i), _) => (pts[i], pts[j], pts[j + 1]),
        (None, Some(&d)) => (d, pts[j + 1], pts[j]),
        (None, None) => return [0.0; 2],
    };
    let side = sign(a[o] - b[o]);
    [side, side * sign(c[k] - b[k]) * b[k]]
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
    fn search(&self, s: Point, t: Point, d0: usize, d1: usize, turn: f32) -> Option<Vec<Point>> {
        let nx = self.xs.len();
        let at = |p: Point| self.ys.partition_point(|&y| y < p[1]) * nx + self.xs.partition_point(|&x| x < p[0]);
        let (start, goal) = (at(s), at(t));
        let end = nx * self.ys.len() * 4;
        let mut cost = vec![f32::INFINITY; end + 1];
        let mut prev = vec![usize::MAX; end + 1];
        let mut done = vec![false; end + 1];
        // 曼哈顿距离：不会高估，A* 第一次取出的就是最优。非负 f32 的位模式和大小同序，直接当堆的键。
        let h = |v: usize| {
            let p = self.point(v);
            (p[0] - t[0]).abs() + (p[1] - t[1]).abs()
        };
        let mut heap = BinaryHeap::new();
        cost[start * 4 + d0] = 0.0;
        heap.push(Reverse((h(start).to_bits(), start * 4 + d0)));
        while let Some(Reverse((_, st))) = heap.pop() {
            if st == end {
                break;
            }
            if std::mem::replace(&mut done[st], true) {
                continue;
            }
            let (v, d, g) = (st / 4, st % 4, cost[st]);
            let mut relax = |to: usize, c: f32, f: f32| {
                if c < cost[to] {
                    cost[to] = c;
                    prev[to] = st;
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
        if prev[end] == usize::MAX {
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

fn centre(r: Rect) -> Point {
    [(r[0] + r[2]) / 2.0, (r[1] + r[3]) / 2.0]
}

fn grow(r: Rect, d: f32) -> Rect {
    [r[0] - d, r[1] - d, r[2] + d, r[3] + d]
}

fn hull(a: Rect, b: Rect) -> Rect {
    [a[0].min(b[0]), a[1].min(b[1]), a[2].max(b[2]), a[3].max(b[3])]
}

#[cfg(test)]
mod tests {
    use super::*;

    /// 两张卡中间隔着一张：线不穿过中间那张，只走横竖。
    #[test]
    fn goes_around() {
        let (a, b, wall) = ([0., 0., 100., 60.], [400., 0., 500., 60.], [200., -40., 300., 100.]);
        let pts = route(a, b, 10.0, 40.0, 100.0, |r| if r[0] < wall[2] && r[2] > wall[0] && r[1] < wall[3] && r[3] > wall[1] { vec![wall] } else { vec![] }).unwrap();
        assert_eq!((pts[0], pts[pts.len() - 1]), ([100.0, 30.0], [400.0, 30.0]));
        for w in pts.windows(2) {
            assert!(w[0][0] == w[1][0] || w[0][1] == w[1][1]);
            let mid = [(w[0][0] + w[1][0]) / 2.0, (w[0][1] + w[1][1]) / 2.0];
            assert!(!(mid[0] > wall[0] && mid[0] < wall[2] && mid[1] > wall[1] && mid[1] < wall[3]));
        }
    }
}
