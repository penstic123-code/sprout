//! 按钮：可带图标；有图标时图标靠左、文字跟在后面，没有图标文字居中。外观默认取部件 button（胶囊钮），也可以换成别的部件：
//! ink_button 墨色实心钮、chip 片、面包屑的纯文字……状态怎么变由部件写的高度定（Theme::ui_style）。

use kb_scene::draw::{Align, Rect};

use crate::{Event, Flags, Icon, Id, ui::Ui};

impl Ui<'_> {
    pub fn button(&mut self, id: Id, rect: Rect, icon: Option<Icon>, label: &str, flags: Flags) {
        self.button_as(id, rect, icon, label, "button", flags);
    }

    pub fn button_as(&mut self, id: Id, rect: Rect, icon: Option<Icon>, label: &str, part: &str, flags: Flags) {
        self.button_faded(id, rect, icon, label, part, flags, 1.0);
    }

    /// 同 `button_as`，字再乘 fade（空标题的"无标题"淡成灰；别处给 1）。
    #[allow(clippy::too_many_arguments)]
    pub fn button_faded(&mut self, id: Id, rect: Rect, icon: Option<Icon>, label: &str, part: &str, flags: Flags, fade: f32) {
        let (r, drawn, s) = self.pressable(id, rect, part, flags);
        let pad = s.padding * self.dpr;
        let (opacity, color) = (s.opacity * fade, s.title.color.alpha(s.title.opacity * s.opacity));
        match icon {
            // 有图标：左边留 padding，图标，空半个 padding，字；右边留 padding。
            Some(icon) => {
                let side = self.size("icon")[0];
                let left = drawn[0] + pad;
                self.draw_icon(icon, [left, drawn[1], left + side, drawn[3]], color);
                self.draw_text([left + side + pad / 2.0, drawn[1], drawn[2] - pad, drawn[3]], 0.0, label, &s.title, opacity, Align::Start);
            }
            None => self.draw_text(drawn, pad, label, &s.title, opacity, Align::Center),
        }
        if r.clicked {
            self.emit(Event::Clicked(id));
        }
    }
}
