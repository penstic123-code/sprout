//! 绘制清单：渲染器唯一认识的东西。坐标全是屏幕物理像素，颜色是算好的 sRGB 0–1。
//! 现有图元见 Prim；透明度层、背景模糊以后按 architecture.md 第 4 节加。

/// [r, g, b, a]，sRGB 0–1。
pub type Color = [f32; 4];
/// [x0, y0, x1, y1]
pub type Rect = [f32; 4];
pub type Point = [f32; 2];

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Fit {
    /// 铺满 rect，多出的裁掉（卡片的图位：明信片、拍立得那样整块是图）。
    Cover,
    /// 整张放进 rect，不裁，按比例留空（编辑页看原图）。
    Contain,
}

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
    /// 实心多边形，用 Paint 铺（渐变、平铺纹理……）。环的规则同 Poly。
    Area { rings: Vec<Vec<Point>>, paint: Paint },
    /// 模糊阴影（发光就是彩色阴影）。
    Shadow { rect: Rect, radius: f32, blur: f32, color: Color },
    Text(Text),
    /// 位图。src 是知识库里的相对路径（kb_domain::image::path 解析好的）；渲染器在后台解码、按显示尺寸缩小后缓存，
    /// 解好之前、文件不在时什么也不画——图位的底色由出图元的人自己先铺。alpha 乘在整张图上（淡入淡出）。
    Image { rect: Rect, src: std::sync::Arc<str>, fit: Fit, alpha: f32 },
    /// 裁剪开始：之后的图元只画在这个圆角矩形里，直到配对的 `Unclip`。可以嵌套，必须配对。
    Clip { rect: Rect, radius: f32 },
    Unclip,
    /// 转动开始：之后的图元绕 center 转 angle（弧度），直到配对的 `Unturn`。可以嵌套，必须配对。
    /// 整张卡歪着贴时用：渲染器对整组做一次仿射变换（投影、文字一起转），图元本身不改不展开。
    Turn { center: Point, angle: f32 },
    Unturn,
}

/// 填充的铺法。平铺纹理的图案由渲染器按种类生成（算法同实验室），这里只说铺哪种、什么颜色、钉在哪。
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Paint {
    Solid(Color),
    /// 径向渐变：圆心、半径、三个色标（位置 0–1，颜色）。
    Radial { center: Point, radius: f32, stops: [(f32, Color); 3] },
    /// 平铺图案：anchor 是图案原点（屏幕像素），scale 是图案的放大倍数。
    Tile { tile: Tile, color: Color, anchor: Point, scale: f32 },
}

/// 平铺图案的种类。
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Tile {
    /// 斜线排线（填充）。
    Hatch,
    /// 网点（填充）。
    Dots,
    /// 颗粒，带浓度 0–1（铅笔线、颗粒填充）。
    Grain(f32),
    /// 桌面底纹：方格、点阵、横线（带间距，屏幕像素）。
    Grid(f32),
    DotGrid(f32),
    Lines(f32),
    /// 纸卡的纸纹：一张真实扫描的纸面灰度图（assets/texture/paper-fiber.png），纤维和轻微的明暗不匀。
    Paper,
}

#[derive(Clone, Debug, Default)]
pub struct DrawList {
    pub background: Color,
    pub items: Vec<Prim>,
}
