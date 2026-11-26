//! 线描小图标（主题 [doodle.*]）怎么画：单色墨线，圆头圆角（restyle-v3.md 2.6，ui-redesign.md「图标」）。
//! 底到面：tint（淡彩）→ paper（形状里的白纸）→ solid（实心墨）→ knock（实心墨上挖白）→ ink（墨线）。
//! 路径按图标边长放大，线宽不跟着放大：调用方给的是屏幕像素（界面图标是 [ui.icon] 的 `$w_ico` × dpr），
//! 所以 12–28 px 的图标一样粗。墨线是干净的折线描边（Prim::Line 本来就是圆头圆角），不走画笔的笔压和抖动。

use kb_theme::{Doodle, Sub};

use crate::draw::{Color, Point, Prim};

/// 一枚图标的颜色和线宽：ink 墨色、paper 纸色（paper 和 knock 层用）、tint 淡彩（没有就不画 tint 层）、width 墨线宽（屏幕像素）。
pub struct Ink {
    pub ink: Color,
    pub paper: Color,
    pub tint: Option<Color>,
    pub width: f32,
}

/// 画在左上角 at、边长 size（屏幕像素）的方框里。
pub fn paint(out: &mut Vec<Prim>, d: &Doodle, at: Point, size: f32, ink: &Ink) {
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
    if ink.ink[3] <= 0.0 || ink.width <= 0.0 {
        return;
    }
    for sub in &d.ink {
        let mut points = map(sub);
        if sub.closed && points.len() > 2 {
            points.push(points[0]);
        }
        if points.len() > 1 {
            out.push(Prim::Line { points, color: ink.ink, width: ink.width });
        }
    }
}
