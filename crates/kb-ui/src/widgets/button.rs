//! 按钮：可带图标；有图标时图标靠左、文字跟在后面，没有图标文字居中。外观默认取部件 button（胶囊钮），也可以换成别的部件：
//! ink_button 墨色实心钮、chip 片、面包屑的纯文字……状态怎么变由部件写的高度定（Theme::ui_style）。

use kb_scene::draw::{Align, Rect};

use crate::{Event, Flags, Icon, Id, paint::fade, ui::Ui};

impl Ui<'_> {
    pub fn button(&mut self, id: Id, rect: Rect, icon: Option<Icon>, label: &str, flags: Flags) {
        self.button_as(id, rect, icon, label, "button", flags);
    }

    pub fn button_as(&mut self, id: Id, rect: Rect, icon: Option<Icon>, label: &str, part: &str, flags: Flags) {
        let (r, drawn, s) = self.pressable(id, rect, part, flags);
        let pad = s.padding * self.dpr;
        let color = fade(s.title.color.0, s.title.opacity * s.opacity);
        let mut text = drawn;
        if let Some(icon) = icon {
            let side = self.size("icon")[0] + pad;
            self.draw_icon(icon, [drawn[0] + pad, drawn[1], drawn[0] + pad + side, drawn[3]], color);
            text[0] += side + pad / 2.0;
        }
        let align = if icon.is_some() { Align::Start } else { Align::Center };
        self.draw_text(text, pad, label, &s.title, s.opacity, align);
        if r.clicked {
            self.emit(Event::Clicked(id));
        }
    }
}
