//! 量字宽的接口。kb-ui 不碰字体和排版库（只有 kb-text 碰 parley），要自己断行的控件（聊天消息）
//! 由调用方传一个实现进来；kb-app 用 kb-render 的 Measurer 实现它，所以量的和画的是同一套排版。

pub trait Measure {
    /// 一行不断行时的宽度，排版单位（逻辑像素，未乘 dpr），含末尾空格和字距（tracking，em）。
    fn width(&mut self, text: &str, font: &str, size: f32, weight: f32, tracking: f32) -> f32;
}
