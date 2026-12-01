//! kb-ui 量字宽的接口接到 kb-text 的 Measurer 上：量的和画的是同一套排版、同一批字体（用户字体由 kb_text::fonts::install
//! 开窗前装好，所以聊天栏、面包屑、提案条、导航栏各持有一个也都拿得到）。
#[derive(Default)]
pub struct Measure(kb_text::Measurer);

impl Measure {
    /// 一段字按 s 折行后的排版结果（与画字共用 kb-text 排版和缓存）。
    pub fn lines(&mut self, s: &kb_text::Style) -> kb_text::Lines {
        self.0.lines(s)
    }
}

impl kb_ui::Measure for Measure {
    fn width(&mut self, text: &str, font: &str, size: f32, weight: f32, tracking: f32) -> f32 {
        self.0.width(text, font, size, weight, tracking)
    }
}
