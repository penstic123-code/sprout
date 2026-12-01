//! 按下之后挪了多远才算拖：卡、文件夹、块、树里的白板都问这一处，阈值只有 `[edit] slop` 一个。
//! 没超过的松手还是一下点击；超过了就是拖，且不会因为又挪回来而变回点击。

use kb_theme::Theme;

/// 一次按下：按下处（物理像素）和是否已经拖动。
#[derive(Clone, Copy, Debug, Default)]
pub struct Press {
    pub from: [f32; 2],
    pub moved: bool,
}

impl Press {
    pub fn at(from: [f32; 2]) -> Self {
        Self { from, moved: false }
    }

    /// 指针到了 q：挪过阈值就记下"拖了"。返回当前是否在拖。
    pub fn track(&mut self, q: [f32; 2], theme: &Theme, dpr: f32) -> bool {
        self.moved |= beyond(self.from, q, theme, dpr);
        self.moved
    }
}

/// q 离 from 超过阈值了没有。
pub fn beyond(from: [f32; 2], q: [f32; 2], theme: &Theme, dpr: f32) -> bool {
    (q[0] - from[0]).hypot(q[1] - from[1]) > theme.edit.slop as f32 * dpr
}
