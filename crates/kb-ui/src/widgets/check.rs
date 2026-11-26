//! 勾选：淡墨细框的小方块（部件 check），勾上变成墨块（check_selected），中间一个勾（颜色取 title，
//! 大小和线宽取 [ui.check_mark]）。勾没勾由调用方持有，点了发 Clicked。

use kb_scene::draw::Rect;

use crate::{Event, Flags, Icon, Id, paint::fade, ui::Ui};

impl Ui<'_> {
    pub fn check(&mut self, id: Id, rect: Rect, on: bool, disabled: bool) {
        let (r, drawn, s) = self.pressable(id, rect, "check", Flags { selected: on, disabled });
        if on {
            self.draw_icon_as(Icon::Check, drawn, fade(s.title.color.0, s.title.opacity * s.opacity), "check_mark");
        }
        if r.clicked {
            self.emit(Event::Clicked(id));
        }
    }
}
