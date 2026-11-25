//! 一张纸（visual-language.md「纸卡片」共同规则）：环境影、接触影、纸色、扫描纸纹、纸边。
//! 远看的纸形、收起的纸叠画的都是这同一张纸，取卡片级的同一组主题值——远近只换纸的大小，不换语言。
//! 只画纸，不画纸上的东西。

use kb_theme::{FillMode, NodeStyle, Pencil, Rgba};

use crate::{
    draw::{Paint, Prim, Rect, Tile},
    pencil::Pen,
};

/// 在 rect（屏幕像素）画一张纸：材质取样式 s（卡片级），纸色 fill 单给（纸叠后面几张是第二种纸）。
/// unit：样式里的影子、纸边宽乘多少成屏幕像素。远看的纸按屏幕像素给：跟着缩放，纸边会细到看不见，就不像纸了。
/// pencil：几何线那支笔（[pencil]，干净），纸边和卡片一样走 Pen 这一个边框入口。
#[allow(clippy::too_many_arguments)]
pub fn paint(out: &mut Vec<Prim>, rect: Rect, s: &NodeStyle, fill: Rgba, pencil: &Pencil, unit: f32, opacity: f32, seed: u64) {
    let fade = |c: Rgba| [c.0[0], c.0[1], c.0[2], c.0[3] * opacity];
    let radius = s.radius * unit;
    // 环境影在下、接触影在上：纸贴着桌面，不浮。
    for sh in [&s.shadow2, &s.shadow].into_iter().filter(|sh| sh.color.0[3] > 0.0) {
        let dy = sh.dy * unit;
        out.push(Prim::Shadow { rect: [rect[0], rect[1] + dy, rect[2], rect[3] + dy], radius, blur: sh.blur * unit, color: fade(sh.color) });
    }
    // 不铺底的风格（蓝图的线稿卡，fill_mode = none）远看也不铺；别的铺法远看都读作平涂。
    if s.fill_mode != FillMode::None {
        out.push(Prim::Fill { rect, radius, color: fade(fill) });
    }
    if s.grain.0[3] > 0.0 {
        let [x0, y0, x1, y1] = rect;
        let paint = Paint::Tile { tile: Tile::Paper, color: fade(s.grain), anchor: [(x0 + x1) / 2.0, (y0 + y1) / 2.0], scale: unit };
        out.push(Prim::Area { rings: vec![vec![[x0, y0], [x1, y0], [x1, y1], [x0, y1]]], paint });
    }
    if s.edge.width > 0.0 {
        Pen { pencil, color: fade(s.edge.color), width: s.edge.width * unit, dpr: unit, seed }.border(out, rect, radius, unit, false);
    }
}
