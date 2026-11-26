//! kb-ui 量字宽的接口接到 kb-render 的 Measurer 上：量的和画的是同一套排版。

use kb_render::Measurer;

pub struct Measure(Measurer);

// 三处持有者（聊天栏、面包屑、提案条）都靠 derive(Default) 构造，拿不到设置；用户加的字体文件要等设置页（E7）把它们改成带字体列表构造，现在量字只认自带和系统字体。
impl Default for Measure {
    fn default() -> Self {
        Self(Measurer::new(&[]))
    }
}

impl kb_ui::Measure for Measure {
    fn width(&mut self, text: &str, font: &str, size: f32, weight: f32) -> f32 {
        self.0.width(text, font, size, weight)
    }
}
