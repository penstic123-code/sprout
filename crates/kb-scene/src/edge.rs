//! 连线：压在节点下面，从面对面的两个连接点出发，走带圆角的横平竖直折线（走法在 route.rs），终点一个箭头。
//! 折线（树形结构）是几何线，干净；稀疏关系的弧线和合并线是画的线（[pencil.brush]），粗细一档。

use std::f32::consts::FRAC_PI_2;

use kb_theme::{EdgeStyle, Edges, Pencil};

use crate::{
    draw::{Align, Color, Point, Prim, Rect, Text},
    basis::Note,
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
/// curve > 0 是手画弧线（弯曲程度，0 = 折线）。箭头是一个实心小三角。
#[derive(Clone, Copy)]
pub struct Route {
    pub corner: f32,
    pub stub: f32,
    pub curve: f32,
    /// 弧线细分：每段多长（屏幕像素）、段数的 [下限, 上限]（主题 [edge] arc_step、arc_samples）。
    pub step: f32,
    pub samples: [f32; 2],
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
        let (curve, c) = bow(pts[0], pts[pts.len() - 1], route.curve, route.step, route.samples);
        (polyline(&curve, false), curve, [c, pts[pts.len() - 1]])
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
        // 纹理原点钉在线的起点：拖动白板时纸纹颗粒跟着线走，不在线上滑。
        pen.line(out, &line, zoom * dpr, dash, 0, pts[0]);
    }
    if arrow > 0.0 {
        out.push(Prim::Poly { rings: vec![vec![feather(p1, d, arrow, 1.0), p1, feather(p1, d, arrow, -1.0)]], color });
    }
    Some(pts)
}

/// 线上的批注：线中点一块桌面色的衬底盖住线，上面一行小号宋体（截断好的字和宽度在 basis.rs 里按快照算好）。
/// 折算到屏幕上小于 note_min 就不画（看不清的字只是一团灰）。text 是 None：这条线正在写批注，
/// 只铺一块最宽的衬底，字由输入框（kb-app note_edit.rs）打在上面。衬底四周多出的边是行高里多出的那半。
pub fn note(out: &mut Vec<Prim>, text: Option<&Note>, mid: Point, style: &Edges, desk: Color, opacity: f32, zoom: f32, dpr: f32) {
    let k = zoom * dpr;
    if text.is_some() && style.note_size * k < style.note_min * dpr {
        return;
    }
    let width = text.map_or(style.note_width, |n| n.width);
    let (w, h) = (width * k, style.note_size * style.note_line * k);
    let pad = (h - style.note_size * k) / 2.0;
    let origin = [mid[0] - w / 2.0, mid[1] - h / 2.0];
    let [r, g, b, a] = desk;
    out.push(Prim::Fill { rect: [origin[0] - pad, origin[1] - pad, origin[0] + w + pad, origin[1] + h + pad], radius: 0.0, color: [r, g, b, a * opacity] });
    let Some(n) = text else { return };
    let [r, g, b, a] = style.note_color.0;
    out.push(Prim::Text(Text {
        text: n.text.clone(),
        font: style.note_font.clone(),
        origin,
        size: style.note_size,
        weight: style.note_weight,
        line_height: style.note_line,
        max_width: style.note_width,
        max_lines: 1,
        align: Align::Start,
        color: [r, g, b, a * opacity],
        scale: k,
    }));
}

/// 从 p0 到 p1 的一条微弯的线（二次曲线，中点往左偏线长的 curve 倍），按屏幕长度细分；返回取样点和控制点（箭头顺着它）。
fn bow(p0: Point, p1: Point, curve: f32, step: f32, samples: [f32; 2]) -> (Vec<Point>, Point) {
    let c = [(p0[0] + p1[0]) / 2.0 - (p1[1] - p0[1]) * curve, (p0[1] + p1[1]) / 2.0 + (p1[0] - p0[0]) * curve];
    let n = ((p1[0] - p0[0]).hypot(p1[1] - p0[1]) / step).ceil().clamp(samples[0], samples[1]) as usize;
    let pts = (0..=n)
        .map(|i| {
            let t = i as f32 / n as f32;
            let (u, v, w) = ((1.0 - t) * (1.0 - t), 2.0 * (1.0 - t) * t, t * t);
            [u * p0[0] + v * c[0] + w * p1[0], u * p0[1] + v * c[1] + w * p1[1]]
        })
        .collect();
    (pts, c)
}

/// 箭头的一翼：从尖端 tip 往回走 len，偏离来向 side 乘 WING 弧度。
fn feather(tip: Point, d: Point, len: f32, side: f32) -> Point {
    let (s, c) = (side * WING).sin_cos();
    [tip[0] - (d[0] * c - d[1] * s) * len, tip[1] - (d[1] * c + d[0] * s) * len]
}

/// 箭头两翼和连线的夹角（弧度），约 29 度。
const WING: f32 = 0.5;

/// 横平竖直的折线 → 拐角处换成四分之一圆弧的轮廓。半径不超过相邻两段的一半（两个拐角共用一段时不打架）。
pub(crate) fn rounded(pts: &[Point], r: f32) -> Contour {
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
/// 是钢笔墨线（[pencil.brush]：笔压带来的粗细起伏、起笔收笔收细，微弯 bend），和稀疏关系的弧线同一支笔、同一档细。
/// 粗细不随条数变（变粗就成了管子），条数每翻一倍墨深 deepen；不写数字。两个矩形叠在一起不画。
/// zoom 让笔性的纹路按世界单位走（缩放时线上的起伏跟着线，不在原地变形）；seed 取两头的 id，拖动缩放不闪。
#[allow(clippy::too_many_arguments)]
pub fn bundle(out: &mut Vec<Prim>, a: &End, b: &End, count: u32, edges: &Edges, pencil: &Pencil, zoom: f32, dpr: f32, seed: u64) {
    let style = &edges.bundle;
    let (Some(p), Some(q)) = (border(a.rect, a.at, b.at), border(b.rect, b.at, a.at)) else { return };
    let [r, g, bl, al] = style.color.0;
    let ink = (al + style.deepen * (count.max(1) as f32).log2()).min(1.0);
    let pencil = pencil.drawn();
    let pen = Pen { pencil: &pencil, color: [r, g, bl, ink * a.opacity.min(b.opacity)], width: style.width * dpr, dpr, seed };
    // 弯的方向按两端排好序再定：同一对子项两个方向各有一条合并线时弯到同一边、叠成一条，不交叉成两道。
    let (p, q) = if (p[0], p[1]) <= (q[0], q[1]) { (p, q) } else { (q, p) };
    let line = polyline(&bow(p, q, style.bend, edges.arc_step * dpr, edges.arc_samples).0, false);
    // 纹理原点钉在线的起点（同 paint）。
    pen.line(out, &line, zoom * dpr, [0.0, 0.0], 0, p);
}

/// 从 from 往 to 的直线离开矩形 r 的那一点；to 在矩形里面（两个子项叠着）就是 None。
fn border(r: Rect, from: Point, to: Point) -> Option<Point> {
    let d = [to[0] - from[0], to[1] - from[1]];
    let exit = |lo: f32, hi: f32, o: f32, v: f32| if v > 0.0 { (hi - o) / v } else if v < 0.0 { (lo - o) / v } else { f32::INFINITY };
    let t = exit(r[0], r[2], from[0], d[0]).min(exit(r[1], r[3], from[1], d[1]));
    (t < 1.0).then(|| [from[0] + d[0] * t, from[1] + d[1] * t])
}
