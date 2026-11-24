//! 图标按钮：只有图标的方按钮。

use kb_scene::draw::Rect;

use crate::{Event, Flags, Icon, Id, paint::fade, ui::Ui};

impl Ui<'_> {
    pub fn icon_button(&mut self, id: Id, rect: Rect, icon: Icon, flags: Flags) {
        let (r, drawn, s) = self.pressable(id, rect, "icon_button", flags);
        self.draw_icon(icon, drawn, fade(s.title.color.0, s.title.opacity * s.opacity));
        if r.clicked {
            self.emit(Event::Clicked(id));
        }
    }
}
