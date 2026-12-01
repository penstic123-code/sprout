//! 量字的取整规则（唯一一份）：控件按字宽定自己的宽，字宽 × dpr 向上取整再多 1 个像素。
//! 多 1 个像素是因为字宽正好等于留的宽时，排版的舍入会把最后一个字折到第二行、被单行截掉。
//! 量字的接口 `Measure` 在 kb-text（实现只有 `Measurer`），kb-ui 不碰字体和排版库，要量字的控件由调用方传一个实现进来，
//! 图标 + 字的钮由 `Ui` 自带的那一个量（`labelled_width`）。

use kb_text::Measure;
use kb_theme::TextStyle;

use crate::paint::font_of;

/// 一行字 t 的整像素宽，单位随 d：逻辑单位的布局（chips、星芒片）传 1.0，物理像素的传 dpr。
pub fn fit(m: &mut dyn Measure, global_font: &str, t: &TextStyle, text: &str, d: f32) -> f32 {
    (m.width(text, font_of(t, global_font), t.size, t.weight, t.tracking) * d).ceil() + 1.0
}
