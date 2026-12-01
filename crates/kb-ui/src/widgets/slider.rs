//! 滑杆：一条横着的浅槽（部件 slider，size[1] 是槽高，槽在 rect 里竖着居中），槽里左边一段墨色（slider_fill），
//! 一颗凸起的纸头（slider_knob，同拨钮的头：悬停抬一档、按下贴回）。值 t（0–1）由调用方持有；
//! 在 rect 里按下就跟着指针走，每帧发 Slid(id, [t, _], 松手了没)。画笔小纸的粗细、透明度、橡皮擦大小和设置页都用它。

use kb_scene::draw::{Prim, Rect};

use crate::{Flags, Id, Response, geom, ui::Ui};

impl Ui<'_> {
    pub fn slider(&mut self, id: Id, rect: Rect, t: f32, disabled: bool) {
        let (r, at) = self.drag(id, rect, !disabled);
        let flags = Flags { selected: false, disabled };
        let track = self.style(id, "slider", &Response { focused: r.focused, ..Response::default() }, flags);
        let knob = id.part("knob");
        let k = self.style(knob, "slider_knob", &Response { hover: r.hover, pressed: r.pressed || at.is_some(), ..Response::default() }, flags);
        let [kw, kh] = k.size.map(|v| v * self.dpr);
        // 头的中心走在槽两头各让出半个头的范围里，头不会伸出槽。
        let (x0, x1) = (rect[0] + kw / 2.0, rect[2] - kw / 2.0);
        let x = x0 + at.map_or(t, |p| p[0]).clamp(0.0, 1.0) * (x1 - x0).max(0.0);
        let cy = geom::centre(rect)[1];
        let th = track.size[1] * self.dpr;
        let slot = self.draw_box(id, [rect[0], cy - th / 2.0, rect[2], cy + th / 2.0], &track);
        let fill = self.look("slider_fill", 0);
        if fill.fill.0[3] > 0.0 && x > slot[0] {
            let radius = (fill.radius * self.dpr).min(geom::height(slot) / 2.0);
            self.sink().push(Prim::Fill { rect: [slot[0], slot[1], x, slot[3]], radius, corner: 1.0, color: fill.fill.0 });
        }
        self.draw_box(knob, [x - kw / 2.0, cy - kh / 2.0, x + kw / 2.0, cy + kh / 2.0], &k);
    }
}
