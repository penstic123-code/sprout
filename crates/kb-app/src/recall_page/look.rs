//! 闪卡页的画法小件：按卡包色取部件样式（`tinted`）、画一块面（`sheet`，同 kb-ui 控件和白板的纸：两层影 + 面）、画一段字（`text`）。
//! 文件夹、浮卡、网格卡都是卡包色的东西，kb-ui 的控件只认主题里写死的部件，所以在这里按"部件 + 这一包的色板"现合一份样式再画。

use kb_scene::{
    draw::{Align, Prim, Rect, Text},
    sheet,
};
use kb_theme::{NodePatch, NodeStyle, TextStyle, Theme};

use crate::measure::Measure;

/// 部件 part 用色板 color（卡包的颜色名）合出来的样子：部件里写 "@solid" "@deck" 的颜色取这一包。
pub fn tinted(theme: &Theme, part: &str, color: &str) -> NodeStyle {
    let tint = NodePatch { tint: Some(color.to_string()), ..NodePatch::default() };
    theme.resolve(theme.ui.parts.get(part).into_iter().chain(std::iter::once(&tint)))
}

/// 一块面：两层影在下，面和棱在上（kb-scene sheet.rs，和控件、卡片同一种材质）。
pub fn sheet(out: &mut Vec<Prim>, r: Rect, s: &NodeStyle, d: f32) {
    let radius = (s.radius * d).min((r[2] - r[0]).min(r[3] - r[1]) / 2.0);
    for sh in [&s.shadow2, &s.shadow] {
        sheet::under(out, r, radius, sh, d, sh.color.0);
    }
    sheet::face(out, r, [radius, sheet::corner(s.corner, radius, r, 0.0)], s.fill, &s.bevel, &s.well, d, 1.0);
}

/// 一段字，左上角在 at，最多宽 w（物理像素）；行数取样式的 max_lines。
pub fn text(out: &mut Vec<Prim>, theme: &Theme, at: [f32; 2], w: f32, text: &str, t: &TextStyle, d: f32, align: Align) {
    if text.is_empty() {
        return;
    }
    out.push(Prim::Text(Text {
        text: text.to_string(),
        font: kb_ui::font_of(t, &theme.global.font).to_string(),
        origin: at,
        size: t.size,
        weight: t.weight,
        line_height: t.line_height,
        max_width: (w / d).max(0.0),
        max_lines: (t.max_lines as u32).max(1),
        align,
        color: [t.color.0[0], t.color.0[1], t.color.0[2], t.color.0[3] * t.opacity],
        scale: d,
        stroke: t.stroke,
        tracking: t.tracking,
        spans: Vec::new(),
    }));
}

/// 一行字的高（物理像素）。
pub fn line(t: &TextStyle, d: f32) -> f32 {
    t.size * t.line_height * d
}

/// 一行字的宽（逻辑像素，乘 dpr 才是屏上）。
pub fn width(m: &mut Measure, theme: &Theme, text: &str, t: &TextStyle) -> f32 {
    kb_ui::Measure::width(m, text, kb_ui::font_of(t, &theme.global.font), t.size, t.weight, t.tracking)
}
