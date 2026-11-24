//! 自绘控件（plan.md 2.1、5.4）：taffy 排版 + 命中检测 + 状态 → DrawList。
//! 不碰窗口和 GPU：输入是自己定义的小事件（input），输出是 DrawList 加"发生了什么"（event）。
//! 外观全来自 kb-theme 的 [ui.*]，过渡全交给 kb-motion；这里不出现颜色、尺寸、时长的字面量。

mod border;
pub mod event;
mod geom;
pub mod icon;
pub mod id;
pub mod input;
pub mod layout;
mod paint;
pub mod state;
pub mod ui;
mod widgets;

pub use event::Event;
pub use geom::Rect;
pub use icon::Icon;
pub use id::Id;
pub use input::{Input, Key};
pub use state::UiState;
pub use ui::{Flags, Output, Response, Ui};
