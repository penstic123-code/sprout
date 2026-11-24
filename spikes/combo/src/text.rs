//! 文字：parley 排版，vello 画字形。白板、侧栏、8.3 对比图都走这一个函数，
//! 验证的是"排好的字形直接交给 vello"这条路（方案第 1 节）。

use parley::{
    FontContext, FontFamily, FontWeight, Layout, LayoutContext, PositionedLayoutItem, StyleProperty,
};
use vello::{
    Glyph, Scene,
    kurbo::Affine,
    peniko::{Color, Fill},
};

/// 方案 5.1 的默认字体，后面两个是兜底。
pub const FONT: &str = "Microsoft YaHei UI, Segoe UI, sans-serif";

pub struct Text {
    fonts: FontContext,
    layouts: LayoutContext<()>,
}

impl Default for Text {
    fn default() -> Self {
        Self { fonts: FontContext::new(), layouts: LayoutContext::new() }
    }
}

impl Text {
    /// size 是排版单位下的字号；画的时候由 transform 统一缩放到屏幕像素。
    pub fn layout(&mut self, s: &str, size: f32, weight: f32, max_width: Option<f32>) -> Layout<()> {
        let mut b = self.layouts.ranged_builder(&mut self.fonts, s, 1.0, true);
        b.push_default(StyleProperty::FontFamily(FontFamily::from(FONT)));
        b.push_default(StyleProperty::FontSize(size));
        b.push_default(StyleProperty::FontWeight(FontWeight::new(weight)));
        let mut l = b.build(s);
        l.break_all_lines(max_width);
        l
    }
}

/// 把一段排好的文字画进 scene。hint 只在"纯平移 + 整数缩放"时有意义，缩放动画中要关掉。
pub fn draw(scene: &mut Scene, layout: &Layout<()>, transform: Affine, color: Color, hint: bool) {
    for line in layout.lines() {
        for item in line.items() {
            let PositionedLayoutItem::GlyphRun(run) = item else { continue };
            let r = run.run();
            // parley 的 NormalizedCoord 是 i16 的包装，vello 要裸 i16：两边类型没统一，这里转一下。
            // 非可变字体时为空，不分配。
            let coords: Vec<i16> = r.normalized_coords().iter().map(|c| c.to_bits()).collect();
            scene
                .draw_glyphs(r.font())
                .font_size(r.font_size())
                .transform(transform)
                .normalized_coords(&coords)
                .hint(hint)
                .brush(color)
                .draw(
                    Fill::NonZero,
                    run.positioned_glyphs().map(|g| Glyph { id: g.id, x: g.x, y: g.y }),
                );
        }
    }
}
