//! 线描小图标（主题 [doodle.*]）怎么画：和卡片边框同一支笔（pencil.rs），所以整个程序看着是一个人画的。
//! 底到面：tint（淡彩）→ paper（形状里的白纸）→ solid（实心墨）→ knock（实心墨上挖白）→ ink（墨线）。
//! 图越大线越粗（调用方给宽度），抖动和出头按图的大小缩小，小图标才不会糊。和 lab/archive/old-canvas/sketch/draw.js 的 doodle 对应。

use kb_theme::{Doodle, Pencil, Sub};

use crate::{
    draw::{Color, Point, Prim},
    path::polyline,
    pencil::Pen,
};

/// 图标的线宽：主题 [pencil] doodle_width 是 doodle_ref 单位大时的宽，图越大越粗（按边长的平方根），尺寸单位。
pub fn width(pencil: &Pencil, size: f32) -> f32 {
    pencil.doodle_width * (size / pencil.doodle_ref).sqrt()
}

/// 一枚图标的颜色和笔：ink 墨色、paper 纸色（paper 和 knock 层用）、tint 淡彩（没有就不画 tint 层）、width 墨线宽（屏幕像素）。
pub struct Ink {
    pub ink: Color,
    pub paper: Color,
    pub tint: Option<Color>,
    pub width: f32,
}

/// 小图标不超过这么大（屏幕上的尺寸单位）时，抖动和出头按比例缩小；再大就是整支笔的力度。
const FULL_PEN: f32 = 64.0;

/// 画在左上角 at、边长 size（屏幕像素）的方框里。unit 是一个尺寸单位的像素数（抖动波长按它走），seed 定形。
#[allow(clippy::too_many_arguments)]
pub fn paint(out: &mut Vec<Prim>, d: &Doodle, at: Point, size: f32, ink: &Ink, pencil: &Pencil, dpr: f32, unit: f32, seed: u64) {
    let k = size / kb_theme::doodle::GRID;
    let map = |s: &Sub| -> Vec<Point> { s.pts.iter().map(|p| [at[0] + p[0] * k, at[1] + p[1] * k]).collect() };
    let fill = |out: &mut Vec<Prim>, layer: &[Sub], color: Color| {
        if color[3] > 0.0 && !layer.is_empty() {
            out.push(Prim::Poly { rings: layer.iter().map(map).collect(), color });
        }
    };
    if let Some(tint) = ink.tint {
        fill(out, &d.tint, tint);
    }
    fill(out, &d.paper, ink.paper);
    fill(out, &d.solid, ink.ink);
    fill(out, &d.knock, ink.paper);
    let f = (size / unit / FULL_PEN).min(1.0);
    let small = Pencil { overshoot: pencil.overshoot * f, jitter: pencil.jitter * f, ..*pencil };
    let pen = Pen { pencil: &small, color: ink.ink, width: ink.width, dpr, seed };
    for (i, sub) in d.ink.iter().enumerate() {
        let pts = map(sub);
        if pts.len() > 1 {
            pen.stroke_path(out, &polyline(&pts, sub.closed), unit, i as u32, at);
        }
    }
}
