//! 连线：两个节点中心之间的一条线，压在节点下面（节点有底色，盖住线头）。

use kb_theme::{EdgeStyle, Pencil};

use crate::{
    draw::{Point, Prim},
    outline,
    pencil::Pen,
};

pub fn paint(out: &mut Vec<Prim>, a: Point, b: Point, style: &EdgeStyle, pencil: &Pencil, zoom: f32, dpr: f32, seed: u64) {
    let width = style.width * dpr;
    if pencil.is_clean() {
        out.push(Prim::Line { points: vec![a, b], color: style.color.0, width });
        return;
    }
    // 沿线长度按世界单位记，缩放时抖动纹路跟着线走。
    let line = outline::line(a, b, pencil.step * dpr, zoom * dpr);
    Pen { pencil, color: style.color.0, width, dpr, seed }.stroke(out, &line, None);
}
