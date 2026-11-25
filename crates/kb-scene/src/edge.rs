//! 连线：压在节点下面，从面对面的两个连接点出发，走带圆角的横平竖直折线（走法在 route.rs），终点一个箭头。
//! 折线（树形结构）和合并线是几何线，干净；稀疏关系的弧线是画的线（[pencil.brush]）。

use std::f32::consts::FRAC_PI_2;

use kb_theme::{Bundle, EdgeStyle, Pencil};

use crate::{
    draw::{Point, Prim, Rect},
    path::{Contour, polyline},
    pencil::Pen,
    route,
};

/// 一端：中心和它在屏幕上占的矩形（不在视野里的节点只有中心，矩形退成一个点），和节点此刻的整体透明度。
#[derive(Clone, Copy)]
pub struct End {
    pub at: Point,
    pub rect: Rect,
    pub opacity: f32,
}

/// 一条线怎么走和箭头怎么画（屏幕像素，调用方按缩放换算好）：corner、stub 是折线的圆角和拐弯处离终点的距离；
/// curve > 0 是手画弧线（弯曲程度，0 = 折线）；open = 箭头画成两笔张开的线，否则是实心小三角。
#[derive(Clone, Copy)]
pub struct Route {
    pub corner: f32,
    pub stub: f32,
    pub curve: f32,
    pub open: bool,
}

/// 画一条连线，返回它走的折线（建议线的悬停命中用）；两头叠在一起不画，返回 None。
#[allow(clippy::too_many_arguments)]
pub fn paint(out: &mut Vec<Prim>, a: &End, b: &End, style: &EdgeStyle, pencil: &Pencil, zoom: f32, dpr: f32, seed: u64, route: Route) -> Option<Vec<Point>> {
    let width = style.width * dpr;
    // 连向淡下去的节点（例如地图上更深的层级）的线跟着淡。
    let [r, g, bl, al] = style.color.0;
    let color = [r, g, bl, al * a.opacity.min(b.opacity)];
    let arrow = style.arrow * dpr;
    let pts = route::elbow(a.rect, b.rect, route.stub, arrow * 0.4)?;
    // 弧线：两端取折线的两头，中间一个控制点；箭头顺着曲线末端的切线。
    let (line, pts, tip) = if route.curve > 0.0 {
        let (p0, p1) = (pts[0], pts[pts.len() - 1]);
        let c = [(p0[0] + p1[0]) / 2.0 - (p1[1] - p0[1]) * route.curve, (p0[1] + p1[1]) / 2.0 + (p1[0] - p0[0]) * route.curve];
        let n = (((p1[0] - p0[0]).hypot(p1[1] - p0[1]) / (6.0 * dpr)).ceil() as usize).clamp(8, 64);
        let curve: Vec<Point> = (0..=n)
            .map(|i| {
                let t = i as f32 / n as f32;
                let (u, v, w) = ((1.0 - t) * (1.0 - t), 2.0 * (1.0 - t) * t, t * t);
                [u * p0[0] + v * c[0] + w * p1[0], u * p0[1] + v * c[1] + w * p1[1]]
            })
            .collect();
        (polyline(&curve, false), curve, [c, p1])
    } else {
        (rounded(&pts, route.corner), pts.clone(), [pts[pts.len() - 2], pts[pts.len() - 1]])
    };
    let [q, p1] = tip;
    let len = (p1[0] - q[0]).hypot(p1[1] - q[1]).max(1e-6);
    let d = [(p1[0] - q[0]) / len, (p1[1] - q[1]) / len];
    // 虚线按屏幕像素写；沿线长度按世界单位记（缩放时抖动纹路跟着线走），所以除以缩放。
    let dash = [style.dash[0] / zoom, style.dash[1] / zoom];
    let solid = dash[0] + dash[1] <= 0.0;
    // 实线的弧线是"画出来的关系"，走画的线 [pencil.brush]（笔压、首尾收细）；折线、合并线是几何线，保持干净。
    // 点线、虚线（引用、例子、AI 建议）本身就是线型，每一小段再收细就没了，也走干净的笔。
    let drawn = pencil.drawn();
    let pencil = if route.curve > 0.0 && solid { &drawn } else { pencil };
    let pen = Pen { pencil, color, width, dpr, seed };
    if pencil.is_clean() && solid {
        out.push(Prim::Line { points: line.flatten(dpr), color, width });
    } else {
        pen.line(out, &line, zoom * dpr, dash, 0, [0.0, 0.0]);
    }
    if arrow <= 0.0 {
        return Some(pts);
    }
    // 箭头：一个实心小三角；或张开的两笔（长短略不同，像手点上去的）。
    if !route.open {
        out.push(Prim::Poly { rings: vec![vec![feather(p1, d, arrow, 1.0), p1, feather(p1, d, arrow, -1.0)]], color });
        return Some(pts);
    }
    for (i, &(k, side)) in [(1.0, 1.0), (0.85, -1.0)].iter().enumerate() {
        let wing = [feather(p1, d, arrow * k, side), p1];
        if pencil.is_clean() {
            out.push(Prim::Line { points: wing.to_vec(), color, width });
        } else {
            pen.line(out, &polyline(&wing, false), zoom * dpr, [0.0, 0.0], 1 + i as u32, [0.0, 0.0]);
        }
    }
    Some(pts)
}

/// 箭头的一翼：从尖端 tip 往回走 len，偏离来向 side 乘 WING 弧度。
fn feather(tip: Point, d: Point, len: f32, side: f32) -> Point {
    let (s, c) = (side * WING).sin_cos();
    [tip[0] - (d[0] * c - d[1] * s) * len, tip[1] - (d[1] * c + d[0] * s) * len]
}

/// 箭头两翼和连线的夹角（弧度），约 29 度（和旧的实心三角翼同一个张角）。
const WING: f32 = 0.5;

/// 横平竖直的折线 → 拐角处换成四分之一圆弧的轮廓。半径不超过相邻两段的一半（两个拐角共用一段时不打架）。
fn rounded(pts: &[Point], r: f32) -> Contour {
    let mut c = Contour::new(pts[0][0], pts[0][1]);
    for w in pts.windows(3) {
        let (a, p, b) = (w[0], w[1], w[2]);
        let (la, lb) = ((p[0] - a[0]).hypot(p[1] - a[1]), (b[0] - p[0]).hypot(b[1] - p[1]));
        let r = r.min(la / 2.0).min(lb / 2.0);
        if r < 0.5 {
            c.line(p[0], p[1]);
            continue;
        }
        let d1 = [(p[0] - a[0]) / la, (p[1] - a[1]) / la];
        let d2 = [(b[0] - p[0]) / lb, (b[1] - p[1]) / lb];
        let center = [p[0] - d1[0] * r + d2[0] * r, p[1] - d1[1] * r + d2[1] * r];
        let a0 = (-d2[1]).atan2(-d2[0]);
        // 屏幕坐标 y 向下：叉积为正是顺时针拐，角度增大。
        let turn = if d1[0] * d2[1] - d1[1] * d2[0] > 0.0 { FRAC_PI_2 } else { -FRAC_PI_2 };
        c.arc(center[0], center[1], r, a0, a0 + turn);
    }
    let end = pts[pts.len() - 1];
    c.line(end[0], end[1]);
    c.done()
}

/// 一条合并线（design/space.md 规则 4）：一个空间里两个子项之间的 count 条关系合成一条直线，端点落在两个矩形的边上；
/// 粗细随条数变（每翻一倍加 grow），不写数字。两个矩形叠在一起不画。
pub fn bundle(out: &mut Vec<Prim>, a: &End, b: &End, count: u32, style: &Bundle, dpr: f32) {
    let (Some(p), Some(q)) = (border(a.rect, a.at, b.at), border(b.rect, b.at, a.at)) else { return };
    let width = (style.width + style.grow * (count as f32).log2()) * dpr;
    let [r, g, bl, al] = style.color.0;
    out.push(Prim::Line { points: vec![p, q], color: [r, g, bl, al * a.opacity.min(b.opacity)], width });
}

/// 从 from 往 to 的直线离开矩形 r 的那一点；to 在矩形里面（两个子项叠着）就是 None。
fn border(r: Rect, from: Point, to: Point) -> Option<Point> {
    let d = [to[0] - from[0], to[1] - from[1]];
    let exit = |lo: f32, hi: f32, o: f32, v: f32| if v > 0.0 { (hi - o) / v } else if v < 0.0 { (lo - o) / v } else { f32::INFINITY };
    let t = exit(r[0], r[2], from[0], d[0]).min(exit(r[1], r[3], from[1], d[1]));
    (t < 1.0).then(|| [from[0] + d[0] * t, from[1] + d[1] * t])
}
