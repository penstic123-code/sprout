//! 抓手：一条看不见的缝，在上面按下往左右拖（改面板宽），双击回默认。不画东西（记号在 grip_marks.rs）；调用方按 `Grip` 改自己的宽、换指针样子。

use kb_scene::draw::Rect;

use crate::{Id, ui::Ui};

/// 这一帧抓手的状态：hot = 指着或拖着（指针要变成左右箭头）；x = 拖着时指针的横坐标、at = 指针位置（物理像素）；done = 松手那一帧（要存盘就在这一帧存）；
/// double = 这一帧完成了一次双击（两次点按相隔不超过 `double_ms`）。
#[derive(Clone, Copy, Debug, Default)]
pub struct Grip {
    pub hot: bool,
    pub x: Option<f32>,
    pub at: Option<[f32; 2]>,
    pub done: bool,
    pub double: bool,
}

impl Ui<'_> {
    /// double_ms：两下最多隔多少毫秒算双击（`[ui.chat_width]`）。
    pub fn grip(&mut self, id: Id, rect: Rect, double_ms: f32) -> Grip {
        let r = self.interact(id, rect, true);
        let held = self.st.active == Some(id) && (self.input.down || self.input.released);
        let double = r.clicked && self.st.grip_click.is_some_and(|t| self.now - t <= f64::from(double_ms) / 1000.0);
        if r.clicked {
            // 双击完成后清掉，第三下不再算。
            self.st.grip_click = (!double).then_some(self.now);
        }
        let at = self.input.pointer.filter(|_| held);
        Grip { hot: r.hover || held, x: at.map(|p| p[0]), at, done: held && self.input.released, double }
    }
}
