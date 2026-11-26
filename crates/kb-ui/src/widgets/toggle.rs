//! 拨钮：凹下去的槽（部件 toggle，开时 toggle_selected 换成墨色）里一颗凸起的纸头（toggle_knob）。
//! 槽只认焦点和开关；悬停、按下落在头上（头是凸起的小件：悬停抬一档、按下贴回）。头的位置走 kb-motion。
//! 开没开由调用方持有，点了（或焦点上按回车 / 空格）发 Clicked。

use kb_scene::draw::Rect;

use crate::{Event, Flags, Id, Response, geom, ui::Ui};

impl Ui<'_> {
    pub fn toggle(&mut self, id: Id, rect: Rect, on: bool, disabled: bool) {
        let r = self.interact(id, rect, !disabled);
        let flags = Flags { selected: on, disabled };
        let track = self.style(id, "toggle", &Response { focused: r.focused, ..Response::default() }, flags);
        let slot = self.draw_box(id, rect, &track);
        let knob = id.part("knob");
        let s = self.style(knob, "toggle_knob", &Response { hover: r.hover, pressed: r.pressed, ..Response::default() }, Flags { selected: false, disabled });
        let [w, h] = s.size.map(|v| v * self.dpr);
        // 头离槽边四周一样远：(槽高 - 头高) / 2；关在左、开在右，中间按过渡走。
        let inset = (geom::height(slot) - h) / 2.0;
        let t = self.glide(knob, if on { 1.0 } else { 0.0 });
        let x = slot[0] + inset + t * (geom::width(slot) - w - 2.0 * inset);
        let y = slot[1] + inset;
        self.draw_box(knob, [x, y, x + w, y + h], &s);
        if r.clicked {
            self.emit(Event::Clicked(id));
        }
    }
}
