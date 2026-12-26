//! kb-ui 自己的输入事件。kb-ui 不碰 winit，由 kb-app 每帧转换后传进来。坐标是屏幕物理像素。

use kb_scene::draw::Point;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Key {
    /// 焦点往后 / 往前一个控件。
    Tab,
    BackTab,
    /// 激活有焦点的控件。
    Enter,
    Space,
    Escape,
    ArrowLeft,
    ArrowRight,
    PageUp,
    PageDown,
}

/// 一帧里发生的输入。按下和松开各有一个"这一帧发生了"的标记，这样一帧内按下又松开的快速点击也不丢。
#[derive(Clone, Debug, Default)]
pub struct Input {
    /// 指针位置；不在窗口里是 None。
    pub pointer: Option<Point>,
    /// 主键此刻是否按着。
    pub down: bool,
    pub pressed: bool,
    /// 这一帧按下主键时按着 Shift（编辑页 Shift+点击接着选）。
    pub shift: bool,
    pub released: bool,
    /// 这一帧松开了右键（次要动作，见 Event::Context）。
    pub context: bool,
    /// 滚轮：内容要往上走多少物理像素（正数 = 看到更靠下的内容）。
    pub wheel: f32,
    pub keys: Vec<Key>,
}

impl Input {
    pub fn key(&self, k: Key) -> bool {
        self.keys.contains(&k)
    }
}
