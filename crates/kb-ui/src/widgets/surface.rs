//! 不可点的静态块：一块底（某个部件的样子），或一行字（某个部件的 title 样式）。
//! 例如聊天输入框的框（字由 egui 打在上面）、会话标题、角上的状态标记。

use kb_scene::draw::{Align, Rect};

use crate::{Id, ui::Ui};

impl Ui<'_> {
    pub fn surface(&mut self, id: Id, rect: Rect, part: &str) {
        let s = self.theme.ui_style(part, &[]);
        self.draw_box(id, rect, &s);
    }

    /// 一行字，垂直居中，左边留部件的 padding。
    pub fn label(&mut self, rect: Rect, text: &str, part: &str) {
        let s = self.theme.ui_style(part, &[]);
        self.draw_text(rect, s.padding * self.dpr, text, &s.title, s.opacity, Align::Start);
    }
}
