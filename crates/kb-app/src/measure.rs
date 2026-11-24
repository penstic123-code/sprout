//! kb-ui 量字宽的接口接到 kb-render 的 Measurer 上：量的和画的是同一套排版。

use kb_render::Measurer;

#[derive(Default)]
pub struct Measure(Measurer);

impl kb_ui::Measure for Measure {
    fn width(&mut self, text: &str, font: &str, size: f32, weight: f32) -> f32 {
        self.0.width(text, font, size, weight)
    }
}
