//! 滑块：值 0–1 由调用方持有；按下或拖动时发 Slid。旋钮的中心走过 [左端 + 半个旋钮, 右端 - 半个旋钮]，旋钮不会伸出控件。

use kb_scene::draw::Rect;

use crate::{Event, Flags, Id, geom, ui::Ui};

impl Ui<'_> {
    pub fn slider(&mut self, id: Id, rect: Rect, value: f32, disabled: bool) {
        let r = self.interact(id, rect, !disabled);
        let track_style = self.theme.ui_style("slider", &[]);
        let rail_style = self.theme.ui_style("slider_rail", &[]);
        let knob_style = self.theme.ui_style("knob", &[]);
        let d = self.dpr;
        let [kw, _] = knob_style.size.map(|v| v * d);
        let [x0, x1] = [rect[0] + kw / 2.0, rect[2] - kw / 2.0];
        let cy = geom::center(rect)[1];
        let half = rail_style.size[1] * d / 2.0;
        let dragging = self.st.active == Some(id) && (self.input.down || self.input.pressed);
        if let (true, Some(p)) = (dragging, self.input.pointer) {
            let v = ((p[0] - x0) / (x1 - x0)).clamp(0.0, 1.0);
            if v != value {
                self.emit(Event::Slid(id, v));
            }
        }
        let fade = if disabled { self.theme.ui_style("button", &["disabled"]).opacity } else { 1.0 };
        let mut track = track_style;
        track.opacity *= fade;
        self.draw_box(id.part("track"), [rect[0], cy - half, rect[2], cy + half], &track);
        let kx = x0 + value.clamp(0.0, 1.0) * (x1 - x0);
        let mut rail = rail_style;
        rail.opacity *= fade;
        self.draw_box(id.part("rail"), [rect[0], cy - half, kx, cy + half], &rail);
        let flags = Flags { disabled, ..Flags::default() };
        let knob_rect = [kx - kw / 2.0, cy - knob_style.size[1] * d / 2.0, kx + kw / 2.0, cy + knob_style.size[1] * d / 2.0];
        let kr = crate::ui::Response { hover: r.hover, pressed: r.pressed, clicked: false, focused: r.focused };
        let ks = self.style(id, "knob", &kr, flags);
        self.draw_box(id.part("knob"), knob_rect, &ks);
    }
}
