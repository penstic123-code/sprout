//! 连线怎么走（规则，不画）：横平竖直的折线，圆角在画的时候加（edge.rs）。只认矩形，不认节点、关系，嵌套布局、组件里的连线都能用。
//! 绕开别的纸在后台算（channel.rs，存成局部坐标的折线）；这里是画的那一帧的事：把存下的走法接到这一帧画出来的两头上（`line`），
//! 没有存下走法的按两头直接走（`elbow`），手动弯过的挪中间那段（design/line-bend.md）。
//! 每个矩形四个连接点：四条边的中点；两个矩形在哪个方向上隔得开（空隙大的那个）就用那个方向上面对面的一对（`facing`）。

use crate::draw::{Point, Rect};

/// 两个矩形之间的折线：起点、拐点、终点（坐标系随调用方）。gap 是线头离边的空隙。
/// 两个矩形在两个方向上都叠在一起时没有面对面的点，返回 None。
pub fn elbow(a: Rect, b: Rect, stub: f32, gap: f32) -> Option<Vec<Point>> {
    // 按横向写；竖向时把坐标轴对调，算完再换回来。
    if facing(a, b)? {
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

/// 一条线这一帧画成什么样（屏幕坐标）：后台算好的走法（已换到屏幕；没有是 None：树状图里临时拉出来的空间、组件里的小图）
/// 接到两头这一帧的矩形上，没有的按两头直接走 `elbow`（stub 是拐弯处离终点多远，接到展开的框里的卡时也是在框外多远拐）；
/// bend 是手动弯法的点（design/line-bend.md）。
/// 返回折线和把手（中间那段上的一点）；两头叠着画不出来返回 None。
pub fn line(path: Option<&[Point]>, a: Rect, b: Rect, stub: f32, bend: Option<Point>) -> Option<(Vec<Point>, Point)> {
    let path = match path {
        Some(p) => simplify(dock(&dock(p, a, stub).into_iter().rev().collect::<Vec<_>>(), b, stub).into_iter().rev()),
        None => elbow(a, b, stub, 0.0).or_else(|| nested(a, b))?,
    };
    // 接上两头后整条缩成一个点（两头的接点重合）：画不出来。
    if path.len() < 2 {
        return None;
    }
    Some(match bend {
        Some(p) => shift(path, p),
        None => {
            let j = (path.len() - 1) / 2;
            let h = [(path[j][0] + path[j + 1][0]) / 2.0, (path[j][1] + path[j + 1][1]) / 2.0];
            (path, h)
        }
    })
}

/// 一个矩形完整套着另一个（展开的父框 ↔ 框内子卡的语义连线）：从内卡最近的那条边中点直连到外框对应边上，保证线可画、可选、可弯。
fn nested(a: Rect, b: Rect) -> Option<Vec<Point>> {
    let encloses = |o: Rect, i: Rect| o[0] < i[0] && o[1] < i[1] && o[2] > i[2] && o[3] > i[3];
    let (outer, inner, flip) = if encloses(a, b) {
        (a, b, false)
    } else if encloses(b, a) {
        (b, a, true)
    } else {
        return None;
    };
    let (cx, cy) = ((inner[0] + inner[2]) / 2.0, (inner[1] + inner[3]) / 2.0);
    let cands = [
        (inner[1] - outer[1], [cx, outer[1]], [cx, inner[1]]),
        (outer[3] - inner[3], [cx, outer[3]], [cx, inner[3]]),
        (inner[0] - outer[0], [outer[0], cy], [inner[0], cy]),
        (outer[2] - inner[2], [outer[2], cy], [inner[2], cy]),
    ];
    let (_, p_out, p_in) = cands.into_iter().min_by(|x, y| x.0.total_cmp(&y.0))?;
    Some(if flip { vec![p_in, p_out] } else { vec![p_out, p_in] })
}

/// 横竖折线整条往一侧平移 d（每段沿自己的法向挪 d）：几条线共用一条走法时（换了代表的线）并排画开。
pub fn offset(path: &[Point], d: f32) -> Vec<Point> {
    let sign = |v: f32| if v > 0.0 { 1.0 } else if v < 0.0 { -1.0 } else { 0.0 };
    let ns: Vec<Point> = path.windows(2).map(|w| [sign(w[1][1] - w[0][1]), -sign(w[1][0] - w[0][0])]).collect();
    path.iter()
        .enumerate()
        .map(|(i, p)| {
            // 两头只有一段；拐点的两段互相垂直，两个法向相加正好落在平移后两段的交点上。
            let m = match (i.checked_sub(1).map(|j| ns[j]), ns.get(i)) {
                (Some(a), Some(b)) => [a[0] + b[0], a[1] + b[1]],
                (Some(a), None) => a,
                (None, Some(&b)) => b,
                (None, None) => [0.0; 2],
            };
            [p[0] + m[0] * d, p[1] + m[1] * d]
        })
        .collect()
}

/// 两个矩形面对面的方向：true = 上下，false = 左右，取隔得开的（空隙大的）那个方向；两个方向上都叠着是 None。
pub fn facing(a: Rect, b: Rect) -> Option<bool> {
    let gx = (b[0] - a[2]).max(a[0] - b[2]);
    let gy = (b[1] - a[3]).max(a[1] - b[3]);
    (gx.max(gy) > 0.0).then_some(gy > gx)
}

/// 走法的起点接到这一帧画出来的矩形 r 上：头一段的走向不变，线头挪到 r 面向下一点的那条边上。
/// r 不在头一段的高度上（换了代表：线连的是展开的框里的卡，走法是按那个框算的）就在框外 stub 处（头一段不够长就在它的半路）
/// 拐两下接过去，框里这一小段不另绕。
fn dock(path: &[Point], r: Rect, stub: f32) -> Vec<Point> {
    let (p0, p1) = (path[0], path[1]);
    let k = if (p1[0] - p0[0]).abs() >= (p1[1] - p0[1]).abs() { 0 } else { 1 };
    let o = 1 - k;
    let mut start = [0.0; 2];
    start[k] = if p1[k] >= (r[k] + r[k + 2]) / 2.0 { r[k + 2] } else { r[k] };
    let on = (r[o]..=r[o + 2]).contains(&p0[o]);
    start[o] = if on { p0[o] } else { (r[o] + r[o + 2]) / 2.0 };
    let mut out = vec![start];
    if !on {
        let mut q = start;
        q[k] = p0[k] + (p1[k] - p0[k]).signum() * stub.min((p1[k] - p0[k]).abs() / 2.0);
        out.push(q);
        q[o] = p0[o];
        out.push(q);
    }
    out.extend_from_slice(&path[1..]);
    out
}

/// 手动弯法：中间那段横着挪到过 p，相邻两段跟着伸缩；把手是 p 落在这段上的那一点。
/// 挪的只能是内段：头尾两段接在卡边上，挪了线头就离开了卡。三段以上时 (n-1)/2 那段总是内段；
/// 没有内段时先劈出一段：只有一段（两头正对）在正中凸出一段（两头各让出四分之一），两段（L 形，接上两头后三段 Z 也会缩成这样）
/// 把头一段从正中劈开，后半截成为可挪的内段。
fn shift(mut path: Vec<Point>, p: Point) -> (Vec<Point>, Point) {
    let at = |a: Point, b: Point, t: f32| [a[0] + (b[0] - a[0]) * t, a[1] + (b[1] - a[1]) * t];
    match path.len() {
        2 => {
            let (a, b) = (path[0], path[1]);
            let (q, r) = (at(a, b, 0.25), at(a, b, 0.75));
            path = vec![a, q, q, r, r, b];
        }
        3 => {
            let m = at(path[0], path[1], 0.5);
            path.splice(1..1, [m, m]);
        }
        _ => {}
    }
    let j = (path.len() - 1) / 2;
    let k = if path[j][1] == path[j + 1][1] { 0 } else { 1 };
    let o = 1 - k;
    (path[j][o], path[j + 1][o]) = (p[o], p[o]);
    let mut h = p;
    h[k] = p[k].clamp(path[j][k].min(path[j + 1][k]), path[j][k].max(path[j + 1][k]));
    (path, h)
}

/// 去掉重复的点和三点一线的中间点（画圆角的拐点必须真拐弯）。
pub(crate) fn simplify(pts: impl IntoIterator<Item = Point>) -> Vec<Point> {
    let mut out: Vec<Point> = Vec::new();
    for p in pts {
        if out.last() == Some(&p) {
            continue;
        }
        if let [.., a, b] = out[..]
            && ((a[0] == b[0] && b[0] == p[0]) || (a[1] == b[1] && b[1] == p[1]))
        {
            out.pop();
        }
        out.push(p);
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    /// 两段的 L 形弯过以后两头还在原处（只挪内段），仍然横竖。
    #[test]
    fn bend_keeps_ends() {
        let (path, _) = shift(vec![[0.0, 0.0], [100.0, 0.0], [100.0, 80.0]], [50.0, 30.0]);
        assert_eq!((path[0], path[path.len() - 1]), ([0.0, 0.0], [100.0, 80.0]));
        assert_eq!((path[1][1], path[path.len() - 2][0]), (0.0, 100.0));
        assert!(path.windows(2).all(|w| w[0][0] == w[1][0] || w[0][1] == w[1][1]));
    }
}
