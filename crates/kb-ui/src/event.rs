//! 控件告诉调用方"发生了什么"。控件的值（开关开没开、滑块在哪、选中哪一行）由调用方持有，
//! 收到事件后改自己的值，下一帧再传进来；这样界面状态只有一份。

use crate::Id;

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Event {
    /// 按钮、图标按钮被点了。
    Clicked(Id),
    /// 开关被拨到新值。
    Toggled(Id, bool),
    /// 滑块被拖到新值（0–1）。
    Slid(Id, f32),
    /// 菜单、列表、标签页选了第几项。
    Picked(Id, usize),
    /// 面板收起（true）或展开（false）。
    Folded(Id, bool),
}
