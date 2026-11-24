//! 绘制清单：渲染器唯一认识的东西。坐标全是屏幕物理像素，颜色是算好的 sRGB 0–1。
//! 现有图元见 Prim；透明度层、图片、背景模糊以后按 architecture.md 第 4 节加。

/// [r, g, b, a]，sRGB 0–1。
pub type Color = [f32; 4];
/// [x0, y0, x1, y1]
pub type Rect = [f32; 4];
pub type Point = [f32; 2];

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Align {
    Start,
    Center,
}

#[derive(Clone, Debug)]
pub struct Text {
    pub text: String,
    pub font: String,
    /// 排版框左上角，屏幕像素。
    pub origin: Point,
    /// 以下四项是排版单位；画的时候整体乘 scale。这样白板缩放时排版结果可以复用。
    pub size: f32,
    pub weight: f32,
    pub line_height: f32,
    pub max_width: f32,
    pub max_lines: u32,
    pub align: Align,
    pub color: Color,
    pub scale: f32,
}

#[derive(Clone, Debug)]
pub enum Prim {
    /// 实心圆角矩形。
    Fill { rect: Rect, radius: f32, color: Color },
    /// 圆角矩形的标准描边（干净线条时用）。
    Stroke { rect: Rect, radius: f32, color: Color, width: f32 },
    /// 一条折线的标准描边。
    Line { points: Vec<Point>, color: Color, width: f32 },
    /// 实心多边形，可以有多个环（非零环绕规则，反向的环是洞）。铅笔笔触用它画。
    Poly { rings: Vec<Vec<Point>>, color: Color },
    /// 模糊阴影（发光就是彩色阴影）。
    Shadow { rect: Rect, radius: f32, blur: f32, color: Color },
    Text(Text),
    /// 裁剪开始：之后的图元只画在这个圆角矩形里，直到配对的 `Unclip`。可以嵌套，必须配对。
    Clip { rect: Rect, radius: f32 },
    Unclip,
}

#[derive(Clone, Debug, Default)]
pub struct DrawList {
    pub background: Color,
    pub items: Vec<Prim>,
}
