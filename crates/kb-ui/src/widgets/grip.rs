//! 抓手：一条看不见的缝，在上面按下往左右拖（改面板宽）。不画东西；调用方按 `Grip` 改自己的宽、换指针样子。

use kb_scene::draw::Rect;

use crate::{Id, ui::Ui};

/// 这一帧抓手的状态：hot = 指着或拖着（指针要变成左右箭头）；x = 拖着时指针的横坐标（物理像素）；done = 松手那一帧（要存盘就在这一帧存）。
#[derive(Clone, Copy, Debug, Default)]
pub struct Grip {
    pub hot: bool,
    pub x: Option<f32>,
    pub done: bool,
}

impl Ui<'_> {
    pub fn grip(&mut self, id: Id, rect: Rect) -> Grip {
        let r = self.interact(id, rect, true);
        let held = self.st.active == Some(id) && (self.input.down || self.input.released);
        Grip { hot: r.hover || held, x: self.input.pointer.map(|p| p[0]).filter(|_| held), done: held && self.input.released }
    }
}
