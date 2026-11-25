//! 连线：压在节点下面，从面对面的两个连接点出发，走带圆角的横平竖直折线（走法在 route.rs），终点一个箭头。
//! 点级别、干净线条时画标准细线。

use std::f32::consts::FRAC_PI_2;

use kb_theme::{Bundle, EdgeStyle, Pencil};

use crate::{
    draw::{Align, Point, Prim, Rect, Text},
    path::{Contour, polyline},
    pencil::Pen,
    route,
};

/// 一端：中心和它在屏幕上占的矩形（不在视野里的节点只有中心，矩形退成一个点），和节点此刻的整体透明度。
pub struct End {
    pub at: Point,
    pub rect: Rect,
    pub opacity: f32,
}

/// 画一条连线，返回它走的折线（建议线的悬停命中用）；两头叠在一起不画，返回 None。
/// corner、stub 是屏幕像素（调用方按缩放换算好）。
#[allow(clippy::too_many_arguments)]
pub fn paint(out: &mut Vec<Prim>, a: &End, b: &End, style: &EdgeStyle, pencil: &Pencil, zoom: f32, dpr: f32, seed: u64, plain: bool, corner: f32, stub: f32) -> Option<Vec<Point>> {
    let width = style.width * dpr;
    // 连向淡下去的节点（例如地图上更深的层级）的线跟着淡。
    let [r, g, bl, al] = style.color.0;
    let color = [r, g, bl, al * a.opacity.min(b.opacity)];
    let arrow = style.arrow * dpr;
    let pts = route::elbow(a.rect, b.rect, stub, arrow * 0.4)?;
    let line = rounded(&pts, corner);
    // 箭头顺着最后一段的方向。
    let (q, p1) = (pts[pts.len() - 2], pts[pts.len() - 1]);
    let len = (p1[0] - q[0]).hypot(p1[1] - q[1]).max(1e-6);
    let d = [(p1[0] - q[0]) / len, (p1[1] - q[1]) / len];
    let (base, wing) = ([p1[0] - d[0] * arrow, p1[1] - d[1] * arrow], [-d[1] * arrow * 0.55, d[0] * arrow * 0.55]);
    let head = [[base[0] + wing[0], base[1] + wing[1]], p1, [base[0] - wing[0], base[1] - wing[1]]];
    // 虚线按屏幕像素写；沿线长度按世界单位记（缩放时抖动纹路跟着线走），所以除以缩放。
    let dash = [style.dash[0] / zoom, style.dash[1] / zoom];
    let solid = dash[0] + dash[1] <= 0.0;
    if plain || (pencil.is_clean() && solid) {
        out.push(Prim::Line { points: line.flatten(dpr), color, width });
        if !plain && arrow > 0.0 {
            out.push(Prim::Line { points: head.to_vec(), color, width });
        }
        return Some(pts);
    }
    let pen = Pen { pencil, color, width, dpr, seed };
    pen.line(out, &line, zoom * dpr, dash, 0, [0.0, 0.0]);
    if arrow > 0.0 {
        pen.line(out, &polyline(&head, false), zoom * dpr, [0.0, 0.0], 1, [0.0, 0.0]);
    }
    Some(pts)
}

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

/// 一条聚合线：count 条超出预算的连线合成一条，粗细随条数变（每翻一倍加 grow），中间写条数。
pub fn bundle(out: &mut Vec<Prim>, a: Point, b: Point, count: usize, style: &Bundle, font: &str, dpr: f32) {
    let width = (style.width + style.grow * (count as f32).log2()) * dpr;
    out.push(Prim::Line { points: vec![a, b], color: style.color.0, width });
    let size = style.label_size * dpr;
    let mid = [(a[0] + b[0]) / 2.0, (a[1] + b[1]) / 2.0 - size * 0.6];
    out.push(Prim::Text(Text {
        text: count.to_string(),
        font: font.to_string(),
        origin: [mid[0] - size * 2.0, mid[1]],
        size,
        weight: style.label_weight,
        line_height: 1.0,
        max_width: size * 4.0,
        max_lines: 1,
        align: Align::Center,
        color: style.label_color.0,
        scale: 1.0,
    }));
}
