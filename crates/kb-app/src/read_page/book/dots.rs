//! 一排色板色点（选区动作条和样式面板共用）：每点是一个"color_dot"热区，选中的画一圈外环。

use kb_scene::draw::Prim;
use kb_theme::Theme;
use kb_ui::{Cursor, Flags, Ui, id::Id as UiId};

use super::{PALETTE, palette_rgba};

/// 从 (x, cy) 起向右排 PALETTE 的点：dot 直径、gap 点距（像素）；current 是选中的色名；part 是这排的点 id 前缀。
pub(super) fn row(ui: &mut Ui, theme: &Theme, d: f32, part: UiId, at: [f32; 2], dot: f32, gap: f32, current: &str) {
    let r = &theme.ui.read;
    let [ring_off, ring_w] = r.ring.map(|v| v * d);
    let ink = theme.ui_style("button", &[]).title.color.0;
    let [mut x, cy] = at;
    for (ci, name) in PALETTE.iter().enumerate() {
        let dr = [x, cy - dot / 2.0, x + dot, cy + dot / 2.0];
        let grow = ui.hit(part.child(ci), dr, "color_dot", Flags::default(), Cursor::Hand).padding * d;
        let drawn = [dr[0] - grow, dr[1] - grow, dr[2] + grow, dr[3] + grow];
        ui.prims([Prim::Fill { rect: drawn, radius: dot / 2.0 + grow, corner: 1.0, color: palette_rgba(theme, name, r.mark).0 }]);
        if current == *name {
            let ring = [dr[0] - ring_off, dr[1] - ring_off, dr[2] + ring_off, dr[3] + ring_off];
            let mut p = Vec::new();
            kb_scene::pencil::ring(&mut p, ring, dot / 2.0 + ring_off, 1.0, ink, ring_w);
            ui.prims(p);
        }
        x += dot + gap;
    }
}
