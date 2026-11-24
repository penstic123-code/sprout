//! 开关：开着就是"选中"状态；旋钮的位置走 kb-motion。值由调用方持有，拨动时发 Toggled。

use kb_scene::draw::Rect;

use crate::{Event, Flags, Id, geom, ui::Ui};

impl Ui<'_> {
    pub fn switch(&mut self, id: Id, rect: Rect, on: bool, disabled: bool) {
        let flags = Flags { selected: on, disabled };
        let (r, drawn, s) = self.pressable(id, rect, "switch", flags);
        let knob = self.theme.ui_style("knob", &[]);
        let [kw, kh] = knob.size.map(|v| v * self.dpr);
        let pad = s.padding * self.dpr;
        let t = self.glide(id.part("knob"), if on { 1.0 } else { 0.0 });
        let x = drawn[0] + pad + t * (geom::width(drawn) - 2.0 * pad - kw);
        let y = geom::center(drawn)[1] - kh / 2.0;
        self.draw_box(id.part("knob"), [x, y, x + kw, y + kh], &knob);
        if r.clicked {
            self.emit(Event::Toggled(id, !on));
        }
    }
}
