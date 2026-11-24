//! 实验 8.1 的程序本体：一个窗口、一个 wgpu 设备，vello 画白板和自绘侧栏，
//! egui 只画侧栏底部那个去掉默认外观的输入框。8.2 复用这里，只多加一个卡片上的输入框。

pub mod app;
pub mod auto;
pub mod board;
pub mod camera;
pub mod gpu;
pub mod input_style;
pub mod logcount;
pub mod readback;
pub mod sidebar;
pub mod text;

pub use app::{Options, Overlay, run};
