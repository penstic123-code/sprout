//! 图标按钮：只有图标的方按钮。外观默认取部件 icon_button，也可以换成别的部件（例如聊天的发送按钮）。

use kb_scene::draw::Rect;

use crate::{Event, Flags, Icon, Id, paint::fade, ui::Ui};

impl Ui<'_> {
    pub fn icon_button(&mut self, id: Id, rect: Rect, icon: Icon, flags: Flags) {
        self.icon_button_as(id, rect, icon, "icon_button", flags);
    }

    pub fn icon_button_as(&mut self, id: Id, rect: Rect, icon: Icon, part: &str, flags: Flags) {
        let (r, drawn, s) = self.pressable(id, rect, part, flags);
        self.draw_icon(icon, drawn, fade(s.title.color.0, s.title.opacity * s.opacity));
        if r.clicked {
            self.emit(Event::Clicked(id));
        }
    }
}
