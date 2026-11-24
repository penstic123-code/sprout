//! 连线：压在节点下面，两头收到节点边上，终点一个箭头（同实验室 lab/scene.js）。
//! 点级别、干净线条时画标准细线。

use kb_theme::{Bundle, EdgeStyle, Pencil};

use crate::{
    draw::{Align, Point, Prim, Rect, Text},
    path::polyline,
    pencil::Pen,
};

/// 一端：中心和它在屏幕上占的矩形（不在视野里的节点只有中心，矩形退成一个点），和节点此刻的整体透明度。
pub struct End {
    pub at: Point,
    pub rect: Rect,
    pub opacity: f32,
}

/// 从中心沿方向 d 走到矩形边上，再留一点空隙（箭头长度的四成）。
fn border(e: &End, d: Point, sign: f32, gap: f32) -> Point {
    let (hw, hh) = ((e.rect[2] - e.rect[0]) / 2.0, (e.rect[3] - e.rect[1]) / 2.0);
    if hw <= 0.0 && hh <= 0.0 {
        return e.at;
    }
    let t = (hw / d[0].abs().max(1e-6)).min(hh / d[1].abs().max(1e-6)) + gap;
    [e.at[0] + d[0] * t * sign, e.at[1] + d[1] * t * sign]
}

#[allow(clippy::too_many_arguments)]
pub fn paint(out: &mut Vec<Prim>, a: &End, b: &End, style: &EdgeStyle, pencil: &Pencil, zoom: f32, dpr: f32, seed: u64, plain: bool) {
    let width = style.width * dpr;
    // 连向淡下去的节点（例如地图上更深的层级）的线跟着淡。
    let [r, g, bl, al] = style.color.0;
    let color = [r, g, bl, al * a.opacity.min(b.opacity)];
    let len = (b.at[0] - a.at[0]).hypot(b.at[1] - a.at[1]);
    if len < 1.0 {
        return;
    }
    let d = [(b.at[0] - a.at[0]) / len, (b.at[1] - a.at[1]) / len];
    let arrow = style.arrow * dpr;
    let gap = arrow * 0.4;
    let (p0, p1) = (border(a, d, 1.0, gap), border(b, d, -1.0, gap));
    // 两个节点叠在一起：不画。
    if (p1[0] - p0[0]) * d[0] + (p1[1] - p0[1]) * d[1] <= gap {
        return;
    }
    let (base, wing) = ([p1[0] - d[0] * arrow, p1[1] - d[1] * arrow], [-d[1] * arrow * 0.55, d[0] * arrow * 0.55]);
    let head = [[base[0] + wing[0], base[1] + wing[1]], p1, [base[0] - wing[0], base[1] - wing[1]]];
    // 虚线按屏幕像素写；沿线长度按世界单位记（缩放时抖动纹路跟着线走），所以除以缩放。
    let dash = [style.dash[0] / zoom, style.dash[1] / zoom];
    let solid = dash[0] + dash[1] <= 0.0;
    if plain || (pencil.is_clean() && solid) {
        out.push(Prim::Line { points: vec![p0, p1], color, width });
        if !plain && arrow > 0.0 {
            out.push(Prim::Line { points: head.to_vec(), color, width });
        }
        return;
    }
    let pen = Pen { pencil, color, width, dpr, seed };
    pen.line(out, &polyline(&[p0, p1], false), zoom * dpr, dash, 0, [0.0, 0.0]);
    if arrow > 0.0 {
        pen.line(out, &polyline(&head, false), zoom * dpr, [0.0, 0.0], 1, [0.0, 0.0]);
    }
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
