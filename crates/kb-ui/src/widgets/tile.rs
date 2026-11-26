//! 样张块（设置页的字体、桌面、画笔，ui-redesign.md「设置规矩」）：平放时一块淡底，当前那块拿起来（部件 `<part>_selected`：卡面 + e1 + 上浮）。
//! 块里的样张由调用方画：拿到的是拿起后的矩形，样张跟着块一起浮起来；底下一行名字用部件的 minor 字。

use kb_scene::draw::{Align, Rect};
use kb_theme::Font;

use crate::{Event, Flags, Id, ui::Ui};

impl Ui<'_> {
    /// 一块样张块；点了发 `Clicked(id)`。sample 在块里名字上面那块地方画样张。
    pub fn tile(&mut self, id: Id, rect: Rect, part: &str, name: &str, selected: bool, sample: impl FnOnce(&mut Self, Rect)) {
        let (r, drawn, s) = self.pressable(id, rect, part, Flags { selected, disabled: false });
        let pad = s.padding * self.dpr;
        let line = s.minor.size * s.minor.line_height * self.dpr;
        let name_row = [drawn[0], drawn[3] - pad - line, drawn[2], drawn[3] - pad];
        self.draw_text(name_row, pad, name, &s.minor, s.opacity, Align::Center);
        sample(self, [drawn[0] + pad, drawn[1] + pad, drawn[2] - pad, name_row[1]]);
        if r.clicked {
            self.emit(Event::Clicked(id));
        }
    }

    /// 样张字：部件 part 的 title 字换成 font（CSS 写法的字体列表），在 rect 里居中一行。字体块用自己的字写示范。
    pub fn sample_text(&mut self, rect: Rect, text: &str, part: &str, font: &str) {
        let s = self.look(part, 0);
        let t = kb_theme::TextStyle { font: Font::intern(font), ..s.title };
        self.draw_text(rect, 0.0, text, &t, s.opacity, Align::Center);
    }
}
