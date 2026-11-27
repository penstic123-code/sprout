//! 图标按钮：只有图标。外观默认取部件 icon_button（平放的导航、工具钮），也可以换成别的部件：
//! round_button 圆钮、square_button 方钮（凸起的纸 + s-ctl）、聊天的发送按钮……

use kb_scene::draw::{Color, Rect};

use crate::{Event, Flags, Icon, Id, ui::Ui};

impl Ui<'_> {
    pub fn icon_button(&mut self, id: Id, rect: Rect, icon: Icon, flags: Flags) {
        self.icon_button_as(id, rect, icon, "icon_button", flags);
    }

    pub fn icon_button_as(&mut self, id: Id, rect: Rect, icon: Icon, part: &str, flags: Flags) {
        let (r, drawn, s) = self.pressable(id, rect, part, flags);
        self.draw_icon(icon, drawn, s.title.color.alpha(s.title.opacity * s.opacity));
        if r.clicked {
            self.emit(Event::Clicked(id));
        }
    }

    /// 同 icon_button_as，选中时图标的淡彩层（主题 [doodle.<名>] 的 tint）垫上部件 tint 的字色：白板工具条的当前工具是黄的。
    pub fn tool_button(&mut self, id: Id, rect: Rect, icon: Icon, part: &str, tint: &str, flags: Flags) {
        let t = self.look(tint, 0);
        let fill = flags.selected.then(|| t.title.color.alpha(t.title.opacity * t.opacity));
        self.filled_button(id, rect, icon, part, fill, flags);
    }

    /// 图标的淡彩层（[doodle.<名>] 的 tint）垫调用方给的颜色：白板工具条的"卡片"钮垫当前卡面的底色。fill 为 None 时同 icon_button_as。
    pub fn filled_button(&mut self, id: Id, rect: Rect, icon: Icon, part: &str, fill: Option<Color>, flags: Flags) {
        let (r, drawn, s) = self.pressable(id, rect, part, flags);
        self.draw_icon_tinted(icon, drawn, s.title.color.alpha(s.title.opacity * s.opacity), fill, "icon");
        if r.clicked {
            self.emit(Event::Clicked(id));
        }
    }
}
