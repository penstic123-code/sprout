//! 带小箭头的标题（聊天面板的会话名）：一行字后面跟一枚小箭头，整块可点，点了发 Clicked；open 时箭头朝上。
//! 字取部件 part 的 title（悬停换色走状态），箭头取部件 `<part>_arrow`：size 是大小，padding 是离字多远，颜色是它的 title。
//! 只有字，不画底。

use kb_scene::draw::{Align, Rect};

use crate::{Event, Flags, Icon, Id, measure::Measure, paint::{fade, font_of}, ui::Ui};

impl Ui<'_> {
    pub fn drop_title(&mut self, id: Id, rect: Rect, text: &str, part: &str, open: bool, m: &mut dyn Measure) {
        let d = self.dpr;
        let r = self.interact(id, rect, true);
        let s = self.style(id, part, &r, Flags { selected: open, disabled: false });
        let arrow_part = format!("{part}_arrow");
        let arrow = self.look(&arrow_part, 0);
        let (size, gap) = (arrow.size[0] * d, arrow.padding * d);
        let room = (rect[2] - rect[0] - size - gap).max(0.0);
        let w = (m.width(text, font_of(&s.title, &self.theme.global.font), s.title.size, s.title.weight, s.title.tracking) * d).min(room);
        // 字框给到能用的全宽：框正好等于量出的宽时，排版的舍入会把最后一个字挤到第二行（只画一行就丢了）。
        self.draw_text([rect[0], rect[1], rect[0] + room, rect[3]], 0.0, text, &s.title, s.opacity, Align::Start);
        let x = rect[0] + w + gap;
        let icon = if open { Icon::ChevronUp } else { Icon::ChevronDown };
        self.draw_icon_as(icon, [x, rect[1], x + size, rect[3]], fade(arrow.title.color.0, arrow.title.opacity), &arrow_part);
        if r.clicked {
            self.emit(Event::Clicked(id));
        }
    }
}
