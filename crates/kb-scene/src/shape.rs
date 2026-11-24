//! 四种卡片形状的规则（形状本身写在主题 [kind.<名>] shape 里）。
//! 四种都是圆角矩形的特例，几何严格标准，区别只在下面三条。

use kb_theme::Shape;

/// 圆角：card 用样式里的，note 方角，pill 和 circle 取短边一半。size 和返回值都是尺寸单位。
pub fn radius(shape: Shape, style_radius: f32, size: [f32; 2]) -> f32 {
    match shape {
        Shape::Card => style_radius,
        Shape::Note => 0.0,
        Shape::Pill | Shape::Circle => size[0].min(size[1]) / 2.0,
    }
}

/// 文字居中（导图节点、中心主题）还是从左上排起（卡片、便签）。
pub fn centered(shape: Shape) -> bool {
    matches!(shape, Shape::Pill | Shape::Circle)
}

/// 有尖角：铅笔的"出头"只在尖角处画。
pub fn sharp(shape: Shape) -> bool {
    shape == Shape::Note
}
