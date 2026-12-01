//! 按钮：可带图标；有图标时图标 + 文字成一组整体居中，没有图标文字居中。外观默认取部件 button（胶囊钮），也可以换成别的部件：
//! ink_button 墨色实心钮、chip 片、面包屑的纯文字……状态怎么变由部件写的高度定（Theme::ui_style）。

use kb_scene::draw::{Align, Rect};
use kb_theme::NodeStyle;

use crate::{Event, Flags, Icon, Id, paint::font_of, ui::Ui};

/// 按钮字前面的小图：线描图标，或一小块真卡面。
enum Lead<'a> {
    Icon(Icon),
    Face(&'a NodeStyle),
}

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
        self.lead_button(id, rect, icon.map(Lead::Icon), label, part, flags, fade);
    }

    /// 带一小块真卡面当前导的按钮（工具条卡面菜单每行一种卡面）：排法同带图标的按钮。
    pub fn face_button(&mut self, id: Id, rect: Rect, look: &NodeStyle, label: &str, part: &str, flags: Flags) {
        self.lead_button(id, rect, Some(Lead::Face(look)), label, part, flags, 1.0);
    }

    #[allow(clippy::too_many_arguments)]
    fn lead_button(&mut self, id: Id, rect: Rect, lead: Option<Lead>, label: &str, part: &str, flags: Flags, fade: f32) {
        let (r, drawn, s) = self.pressable(id, rect, part, flags);
        let pad = s.padding * self.dpr;
        let (opacity, color) = (s.opacity * fade, s.title.color.alpha(s.title.opacity * s.opacity));
        match lead {
            // 有图标：图标 + 半个 padding + 字作为一组，整组在按钮里居中（宽按钮右边不再空一大块），无底板的行靠左；
            // 组比里框还宽时靠左对齐，字由 draw_text 在剩下的宽度里截断。
            Some(lead) => {
                let side = self.size("icon")[0];
                let gap = pad / 2.0;
                let font = font_of(&s.title, &self.theme.global.font).to_string();
                let text_w = if label.is_empty() { 0.0 } else { self.st.text.width(label, &font, s.title.size, s.title.weight, s.title.tracking).ceil() * self.dpr + 1.0 };
                let (inner_l, inner_r) = (drawn[0] + pad, drawn[2] - pad);
                let group = side + gap + text_w;
                // 只有带底板的钮（胶囊）居中；没有底的菜单行、列表行（静止时底是透明）靠左，整行一条读线。
                let plate = self.look(part, 0).fill.0[3] > 0.0;
                let left = if plate { (inner_l + (inner_r - inner_l - group) / 2.0).max(inner_l) } else { inner_l };
                let slot = [left, drawn[1], left + side, drawn[3]];
                match lead {
                    Lead::Icon(icon) => self.draw_icon(icon, slot, color),
                    Lead::Face(look) => {
                        // 方方一小块（和图标同大），垂直居中，不随行高拉长。
                        let mid = (drawn[1] + drawn[3]) / 2.0;
                        self.face_swatch([slot[0], mid - side / 2.0, slot[2], mid + side / 2.0], look);
                    }
                }
                self.draw_text([left + side + gap, drawn[1], inner_r, drawn[3]], 0.0, label, &s.title, opacity, Align::Start);
            }
            None => self.draw_text(drawn, pad, label, &s.title, opacity, Align::Center),
        }
        if r.clicked {
            self.emit(Event::Clicked(id));
        }
    }
}
