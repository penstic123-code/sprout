//! 连线怎么走（规则，不画；design/visual.md「连线和关系」）。
//! 每个矩形四个连接点：上下左右四条边的中点。上下隔得开（一个整个在另一个上面）就用上下面对面的一对点，
//! 否则用左右的一对——树是一层层往下长的，按上下优先，斜着隔开的两张卡也从下边出发、从上边进入；
//! 中间走横平竖直的折线，拐弯处离终点近（stub）：从同一个矩形连出去的几条线共用一段主干，到终点前才分岔。
//! 只认矩形，不认节点、关系：嵌套布局、组件里的连线都能用。圆角在画的时候加（edge.rs）。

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
