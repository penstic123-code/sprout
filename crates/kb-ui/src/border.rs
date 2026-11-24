//! 控件的边框：和白板同一套铅笔笔触（kb-scene 的 outline + pencil）；笔触参数全关时就是标准描边。

use kb_scene::{
    draw::{Color, Prim, Rect},
    outline,
    pencil::Pen,
};
use kb_theme::Pencil;

pub fn draw(out: &mut Vec<Prim>, pencil: &Pencil, rect: Rect, radius: f32, width: f32, color: Color, dpr: f32, seed: u64) {
    if pencil.is_clean() {
        out.push(Prim::Stroke { rect, radius, color, width });
        return;
    }
    let (line, len) = outline::round_rect(rect, radius, pencil.step * dpr, dpr);
    Pen { pencil, color, width, dpr, seed }.stroke(out, &line, Some(len));
}
