//! 抓手：一条看不见的缝，在上面按下往左右拖（改面板宽），双击回默认。不画东西（记号在 grip_marks.rs）；调用方按 `Grip` 改自己的宽（指针的左右箭头这里报）。

use kb_scene::draw::Rect;

use crate::{Cursor, Id, ui::Ui};

/// 这一帧抓手的状态：hot = 指着或拖着（指针要变成左右箭头）；x = 拖着时指针的横坐标、at = 指针位置（物理像素）；done = 松手那一帧（要存盘就在这一帧存）；
/// double = 这一帧完成了一次双击（两次点按相隔不超过 `double_secs` 秒；按下到松手指针挪过 `slop` 的是拖，不算一下点按）。
#[derive(Clone, Copy, Debug, Default)]
pub struct Grip {
    pub hot: bool,
    pub x: Option<f32>,
    pub at: Option<[f32; 2]>,
    pub done: bool,
    pub double: bool,
}

impl Ui<'_> {
    /// double_secs：两下最多隔多少秒算双击；slop：按下到松手指针最多挪多少（逻辑像素）还算点按（都在 `[ui.chat_width]`）。
    pub fn grip(&mut self, id: Id, rect: Rect, double_secs: f32, slop: f32) -> Grip {
        let r = self.interact_as(id, rect, true, Cursor::ResizeEw);
        let held = self.st.active == Some(id) && (self.input.down || self.input.released);
        if self.st.active == Some(id) && self.input.down {
            self.cursor_hold(Cursor::ResizeEw);
        }
        if held && self.input.pressed {
            self.st.grip_press = self.input.pointer.map(|p| p[0]);
        }
        // 拖完松手那一下也是"点击"（松手时指针还在抓手上，抓手跟着面板边走）：挪过 slop 的不算点按，也不留给下一下凑双击。
        let tap = r.clicked && self.st.grip_press.zip(self.input.pointer).is_some_and(|(a, p)| (p[0] - a).abs() <= slop * self.dpr);
        let double = tap && self.st.grip_click.is_some_and(|t| self.now - t <= f64::from(double_secs));
        if r.clicked {
            // 双击完成后清掉，第三下不再算；拖完的松手也清掉。
            self.st.grip_click = (tap && !double).then_some(self.now);
        }
        let at = self.input.pointer.filter(|_| held);
        Grip { hot: r.hover || held, x: at.map(|p| p[0]), at, done: held && self.input.released, double }
    }
}
