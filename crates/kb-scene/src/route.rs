//! 连线怎么走（规则，不画；design/visual.md「连线和关系」）。
//! 每个矩形四个连接点：上下左右四条边的中点。上下隔得开（一个整个在另一个上面）就用上下面对面的一对点，
//! 否则用左右的一对——树是一层层往下长的，按上下优先，斜着隔开的两张卡也从下边出发、从上边进入；
//! 中间走横平竖直的折线，拐弯处离终点近（stub）：从同一个矩形连出去的几条线共用一段主干，到终点前才分岔。
//! 只认矩形，不认节点、关系：嵌套布局、组件里的连线都能用。圆角在画的时候加（edge.rs）。
//! 手动弯过的线不走折线（`bent`）：两头从卡片中心朝弯过的那一点走出卡边，中间一个控制点（design/line-bend.md）。

use crate::draw::{Point, Rect};

/// 两个矩形之间的折线：起点、拐点、终点（屏幕坐标）。gap 是线头离边的空隙。
/// 两个矩形在两个方向上都叠在一起时没有面对面的点，返回 None。
pub fn elbow(a: Rect, b: Rect, stub: f32, gap: f32) -> Option<Vec<Point>> {
    // 两个方向上的空隙（负数 = 这个方向上叠着）。
    let gx = (b[0] - a[2]).max(a[0] - b[2]);
    let gy = (b[1] - a[3]).max(a[1] - b[3]);
    if gx.max(gy) <= gap * 2.0 {
        return None;
    }
    // 按横向写；竖向时把坐标轴对调，算完再换回来。
    if gy > gap * 2.0 {
        let flip = |r: Rect| [r[1], r[0], r[3], r[2]];
        Some(across(flip(a), flip(b), stub, gap).into_iter().map(|p| [p[1], p[0]]).collect())
    } else {
        Some(across(a, b, stub, gap))
    }
}

/// 只走横向的折线：从 a 面向 b 的竖边中点出发，到 b 面向 a 的竖边中点（树状图的父子线直接用，不看上下）。
pub fn across(a: Rect, b: Rect, stub: f32, gap: f32) -> Vec<Point> {
    let dir = if b[0] >= a[2] { 1.0 } else { -1.0 };
    let mid = |r: Rect| (r[1] + r[3]) / 2.0;
    let side = |r: Rect, s: f32| if s > 0.0 { r[2] } else { r[0] };
    let p0 = [side(a, dir) + dir * gap, mid(a)];
    let p1 = [side(b, -dir) - dir * gap, mid(b)];
    let mut pts = vec![p0];
    if (p0[1] - p1[1]).abs() > 0.5 {
        let x = p1[0] - dir * stub.min((p1[0] - p0[0]).abs() / 2.0);
        pts.extend([[x, p0[1]], [x, p1[1]]]);
    }
    pts.push(p1);
    pts
}

/// 弯过的线：线在参数 0.5 处经过 p（屏幕坐标），返回起点、控制点、终点。
/// 两端从各自中心朝 p 走出矩形，再空出 gap；p 落在矩形里时朝另一头的中心走。两个矩形叠着（朝哪都走不出去）返回 None。
pub fn bent(a: Rect, ac: Point, b: Rect, bc: Point, p: Point, gap: f32) -> Option<[Point; 3]> {
    let end = |r: Rect, c: Point, other: Point| {
        let (q, to) = border(r, c, p).map(|q| (q, p)).or_else(|| border(r, c, other).map(|q| (q, other)))?;
        let (dx, dy) = (to[0] - c[0], to[1] - c[1]);
        let l = dx.hypot(dy);
        Some([q[0] + dx / l * gap, q[1] + dy / l * gap])
    };
    let (p0, p1) = (end(a, ac, bc)?, end(b, bc, ac)?);
    // 二次曲线 B(0.5) = (p0 + 2c + p1) / 4：要它正好过 p，控制点就是 2p − (p0 + p1) / 2。
    Some([p0, [2.0 * p[0] - (p0[0] + p1[0]) / 2.0, 2.0 * p[1] - (p0[1] + p1[1]) / 2.0], p1])
}

/// 从 from 往 to 的直线离开矩形 r 的那一点；to 在矩形里面就是 None。
pub fn border(r: Rect, from: Point, to: Point) -> Option<Point> {
    let d = [to[0] - from[0], to[1] - from[1]];
    let exit = |lo: f32, hi: f32, o: f32, v: f32| if v > 0.0 { (hi - o) / v } else if v < 0.0 { (lo - o) / v } else { f32::INFINITY };
    let t = exit(r[0], r[2], from[0], d[0]).min(exit(r[1], r[3], from[1], d[1]));
    (t < 1.0).then(|| [from[0] + d[0] * t, from[1] + d[1] * t])
}

/// 绕开纸叠（design/recursive-expand.md 第 4 节）：a、b 两头中心的连线被别的纸挡住时，给线一个拐点。
/// 弦的中点沿法向推到挡路的纸外面再空出 gap，两侧各试一次，取推得少、而且过这一点的二次曲线（就是 `bent` 那条）
/// 不碰任何纸的那侧。没挡住、两头叠着、或两侧都绕不开都返回 None：照旧压在纸下。
/// `near(r)` 给落在矩形 r 里的纸（调用方按自己的索引查，不含 a、b 自己）：只认矩形，坐标系随调用方。
/// 只用一个拐点（不建可见图、不找最短路）：连的总是同一空间的两个兄弟，障碍只随快照变，算一次存下来。
pub fn detour(a: Rect, b: Rect, gap: f32, near: impl Fn(Rect) -> Vec<Rect>) -> Option<Point> {
    let (ac, bc) = (centre(a), centre(b));
    let (p0, p1) = (border(a, ac, bc)?, border(b, bc, ac)?);
    let blocked: Vec<Rect> = near(hull(&[p0, p1])).into_iter().filter(|r| crosses(p0, p1, *r)).collect();
    if blocked.is_empty() {
        return None;
    }
    let (dx, dy) = (bc[0] - ac[0], bc[1] - ac[1]);
    let l = dx.hypot(dy);
    let (m, n) = ([(ac[0] + bc[0]) / 2.0, (ac[1] + bc[1]) / 2.0], [-dy / l, dx / l]);
    // 一侧：推到挡路的纸都在这一侧的外面；推完的曲线又碰到新的纸就把它也算进来再推，碰到已经算过的就是这侧绕不开。
    let side = |s: f32| {
        let mut walls = blocked.clone();
        loop {
            let d = walls.iter().flat_map(|r| [[r[0], r[1]], [r[2], r[1]], [r[0], r[3]], [r[2], r[3]]]).map(|c| s * ((c[0] - m[0]) * n[0] + (c[1] - m[1]) * n[1])).fold(0.0f32, f32::max) + gap;
            let p = [m[0] + s * n[0] * d, m[1] + s * n[1] * d];
            let [q0, c, q1] = bent(a, ac, b, bc, p, 0.0)?;
            let pts: Vec<Point> = (0..=SAMPLES).map(|i| quad(q0, c, q1, i as f32 / SAMPLES as f32)).collect();
            match near(hull(&[q0, c, q1])).into_iter().find(|r| pts.windows(2).any(|w| crosses(w[0], w[1], *r))) {
                None => return Some((d, p)),
                Some(r) if walls.contains(&r) => return None,
                Some(r) => walls.push(r),
            }
        }
    };
    match (side(1.0), side(-1.0)) {
        (Some(x), Some(y)) => Some(if x.0 <= y.0 { x.1 } else { y.1 }),
        (x, y) => x.or(y).map(|v| v.1),
    }
}

/// 碰撞检查时曲线取几段：拐点只有一个、曲线很平，十几段足够贴住。
const SAMPLES: usize = 16;

fn centre(r: Rect) -> Point {
    [(r[0] + r[2]) / 2.0, (r[1] + r[3]) / 2.0]
}

/// 几个点的外接矩形（二次曲线整个落在控制点的凸包里，查这一块就够）。
fn hull(pts: &[Point]) -> Rect {
    pts.iter().fold([f32::INFINITY, f32::INFINITY, f32::NEG_INFINITY, f32::NEG_INFINITY], |r, p| [r[0].min(p[0]), r[1].min(p[1]), r[2].max(p[0]), r[3].max(p[1])])
}

/// 二次曲线 p0 → p1（控制点 c）在参数 t 处的点。
pub(crate) fn quad(p0: Point, c: Point, p1: Point, t: f32) -> Point {
    let (u, v, w) = ((1.0 - t) * (1.0 - t), 2.0 * (1.0 - t) * t, t * t);
    [u * p0[0] + v * c[0] + w * p1[0], u * p0[1] + v * c[1] + w * p1[1]]
}

/// 线段 p → q 穿不穿过矩形 r（Liang–Barsky 裁剪：留下的参数区间不空就是穿过）。
fn crosses(p: Point, q: Point, r: Rect) -> bool {
    let d = [q[0] - p[0], q[1] - p[1]];
    let (mut lo, mut hi) = (0.0f32, 1.0f32);
    for (v, a, b) in [(d[0], r[0] - p[0], r[2] - p[0]), (d[1], r[1] - p[1], r[3] - p[1])] {
        if v == 0.0 {
            if a > 0.0 || b < 0.0 {
                return false;
            }
            continue;
        }
        let (t0, t1) = (a / v, b / v);
        lo = lo.max(t0.min(t1));
        hi = hi.min(t0.max(t1));
    }
    lo < hi
}
