//! 胶带：一条半透明的小矩形，横跨上边中间（便签皮肤用）。

use kb_theme::TapeStyle;

use crate::draw::{Color, Prim, Rect};

pub fn paint(out: &mut Vec<Prim>, tape: &TapeStyle, r: Rect, k: f32, fade: &dyn Fn(Color) -> Color) {
    if tape.color.0[3] <= 0.0 {
        return;
    }
    let [hw, hh] = [tape.size[0] * k / 2.0, tape.size[1] * k / 2.0];
    let cx = (r[0] + r[2]) / 2.0;
    out.push(Prim::Fill { rect: [cx - hw, r[1] - hh, cx + hw, r[1] + hh], radius: 0.0, color: fade(tape.color.0) });
}
