//! 图标按钮：只有图标。外观默认取部件 icon_button（平放的导航、工具钮），也可以换成别的部件：
//! round_button 圆钮、square_button 方钮（凸起的纸 + s-ctl）、聊天的发送按钮……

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
