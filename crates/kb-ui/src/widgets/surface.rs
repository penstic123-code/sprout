//! 不可点的静态块：一块底（某个部件的样子），或一行字（某个部件的 title 样式）。
//! 例如聊天输入框的框（字由 egui 打在上面）、会话标题、角上的状态标记。

use kb_scene::draw::{Align, Rect};

use crate::{Icon, Id, ui::Ui};

impl Ui<'_> {
    pub fn surface(&mut self, id: Id, rect: Rect, part: &str) {
        let s = self.look(part, 0);
        self.draw_box(id, rect, &s);
    }

    /// 一行字，垂直居中，左边留部件的 padding。
    pub fn label(&mut self, rect: Rect, text: &str, part: &str) {
        self.label_faded(rect, text, part, 1.0);
    }

    /// 同 `label`，字再乘 fade（空标题的"无标题"淡成灰；别处给 1）。
    pub fn label_faded(&mut self, rect: Rect, text: &str, part: &str, fade: f32) {
        let s = self.look(part, 0);
        self.draw_text(rect, s.padding * self.dpr, text, &s.title, s.opacity * fade, Align::Start);
    }

    /// 一行字，在 rect 里居中（播放的"3 / 12"：字宽随数字变，不靠调用方量）。
    /// 空状态：一个词，在 rect 里居中（样式 [ui.empty]）。屏上不写说明句。
    pub fn empty(&mut self, rect: Rect, text: &str) {
        self.label_centered(rect, text, "empty");
    }

    pub fn label_centered(&mut self, rect: Rect, text: &str, part: &str) {
        let s = self.look(part, 0);
        self.draw_text(rect, 0.0, text, &s.title, s.opacity, Align::Center);
    }
}

impl Ui<'_> {
    /// 同 `icon`，大小和线宽也取部件 part（size、stroke）：比界面图标大的那几枚（logo）。
    pub fn icon_as(&mut self, rect: Rect, icon: Icon, part: &str) {
        let s = self.look(part, 0);
        self.draw_icon_as(icon, rect, s.title.color.alpha(s.title.opacity * s.opacity), part);
    }

    /// 不可点的图标，画在 rect 正中；颜色取部件 part 的 title（例如搜索行首的放大镜）。
    pub fn icon(&mut self, rect: Rect, icon: Icon, part: &str) {
        let s = self.look(part, 0);
        self.draw_icon(icon, rect, s.title.color.alpha(s.title.opacity * s.opacity));
    }
}

impl Ui<'_> {
    /// 一块底，样子由调用方合好（`Theme::ui_style(部件, 状态)` 取一档，或换上数据里的颜色，例如区域色），不可点。
    pub fn styled(&mut self, id: Id, rect: Rect, s: &kb_theme::NodeStyle) {
        self.draw_box(id, rect, s);
    }
}
