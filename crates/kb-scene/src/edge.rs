//! 连线：压在节点下面，走带圆角的横平竖直折线（怎么走在 channel.rs、route.rs，这里只画）。
//! 两头各一个实心小圆点（[edge.*] dot），终点可选一个箭头（arrow，定稿是 0）。
//! 关系线、合并线都是几何线（主题 [pencil]，干净），不走画的线的笔压（visual-language.md「两类线不混」）。

use std::f32::consts::FRAC_PI_2;

use kb_theme::{EdgeStyle, Edges, Pencil};

use crate::{
    draw::{Align, Color, Point, Prim, Rect, Text},
    basis::Note,
    path::Contour,
    pencil::Pen,
};

/// 一端：中心和它在屏幕上占的矩形（不在视野里的节点只有中心，矩形退成一个点），和节点此刻的整体透明度。
#[derive(Clone, Copy)]
pub struct End {
    pub at: Point,
    pub rect: Rect,
    pub opacity: f32,
}

/// 画一条连线：pts 是它走的折线（屏幕坐标，`route::line` 给的），corner 是拐角圆角半径（屏幕像素）。
#[allow(clippy::too_many_arguments)]
pub fn paint(out: &mut Vec<Prim>, a: &End, b: &End, pts: &[Point], style: &EdgeStyle, pencil: &Pencil, zoom: f32, dpr: f32, seed: u64, corner: f32) {
    let width = style.width * dpr;
    // 连向淡下去的节点（例如地图上更深的层级）的线跟着淡。
    let [r, g, bl, al] = style.color.0;
    let color = [r, g, bl, al * a.opacity.min(b.opacity)];
    let line = rounded(pts, corner);
    // 虚线按屏幕像素写；沿线长度按世界单位记（缩放时抖动纹路跟着线走），所以除以缩放。
    let dash = [style.dash[0] / zoom, style.dash[1] / zoom];
    let pen = Pen { pencil, color, width, dpr, seed };
    if pencil.is_clean() && dash[0] + dash[1] <= 0.0 {
        out.push(Prim::Line { points: line.flatten(dpr), color, width });
    } else {
        // 纹理原点钉在线的起点：拖动白板时纸纹颗粒跟着线走，不在线上滑。
        pen.line(out, &line, zoom * dpr, dash, 0, pts[0]);
    }
    // 箭头顺着最后一段；圆点的圆心就是线的两头，一半压在纸下（样张同样）。
    let (q, p1) = (pts[pts.len() - 2], pts[pts.len() - 1]);
    let arrow = style.arrow * dpr;
    if arrow > 0.0 {
        let len = (p1[0] - q[0]).hypot(p1[1] - q[1]).max(1e-6);
        let d = [(p1[0] - q[0]) / len, (p1[1] - q[1]) / len];
        out.push(Prim::Poly { rings: vec![vec![feather(p1, d, arrow, 1.0), p1, feather(p1, d, arrow, -1.0)]], color });
    }
    let dot = style.dot * dpr;
    if dot > 0.0 {
        for c in [pts[0], p1] {
            out.push(Prim::Fill { rect: [c[0] - dot, c[1] - dot, c[0] + dot, c[1] + dot], radius: dot, corner: 1.0, color });
        }
    }
}

/// 线上的批注：线中点一块桌面色的衬底盖住线，上面一行小号宋体（截断好的字和宽度在 basis.rs 里按快照算好）。
/// 折算到屏幕上小于 note_min 就不画（看不清的字只是一团灰）。text 是 None：这条线正在写批注，
/// 只铺一块最宽的衬底，字由输入框（kb-app note_edit.rs）打在上面。衬底四周多出的边是行高里多出的那半。
/// 返回衬底的矩形（弯线把手要让开它）；没画就是 None。
pub fn note(out: &mut Vec<Prim>, text: Option<&Note>, mid: Point, style: &Edges, desk: Color, opacity: f32, zoom: f32, dpr: f32) -> Option<Rect> {
    let k = zoom * dpr;
    if text.is_some() && style.note_size * k < style.note_min * dpr {
        return None;
    }
    let width = text.map_or(style.note_width, |n| n.width);
    let (w, h) = (width * k, style.note_size * style.note_line * k);
    let pad = (h - style.note_size * k) / 2.0;
    let origin = [mid[0] - w / 2.0, mid[1] - h / 2.0];
    let [r, g, b, a] = desk;
    let backing = [origin[0] - pad, origin[1] - pad, origin[0] + w + pad, origin[1] + h + pad];
    out.push(Prim::Fill { rect: backing, radius: 0.0, corner: 1.0, color: [r, g, b, a * opacity] });
    let Some(n) = text else { return Some(backing) };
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
        stroke: 0.0,
        tracking: n.tracking,
        spans: Vec::new(),
    }));
    Some(backing)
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

/// 一条合并线（design/space.md 规则 4）：一个空间里两个子项之间的 count 条关系合成一条线，走法和关系线一样（pts、corner 同 `paint`）；
/// 是几何线（主题 [pencil]，干净），和关系线同一支笔。
/// 粗细不随条数变（变粗就成了管子），条数每翻一倍墨深 deepen；不写数字。
/// zoom 让笔性的纹路按世界单位走（缩放时线上的起伏跟着线，不在原地变形）；seed 取两头的 id，拖动缩放不闪。
#[allow(clippy::too_many_arguments)]
pub fn bundle(out: &mut Vec<Prim>, a: &End, b: &End, pts: &[Point], count: u32, edges: &Edges, pencil: &Pencil, zoom: f32, dpr: f32, seed: u64, corner: f32) {
    let style = &edges.bundle;
    let [r, g, bl, al] = style.color.0;
    let ink = (al + style.deepen * (count.max(1) as f32).log2()).min(1.0);
    let pen = Pen { pencil, color: [r, g, bl, ink * a.opacity.min(b.opacity)], width: style.width * dpr, dpr, seed };
    // 纹理原点钉在线的起点（同 paint）。
    pen.line(out, &rounded(pts, corner), zoom * dpr, [0.0, 0.0], 0, pts[0]);
}
