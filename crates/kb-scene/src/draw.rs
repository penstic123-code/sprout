//! 绘制清单：渲染器唯一认识的东西。坐标全是屏幕物理像素，颜色是算好的 sRGB 0–1。
//! 现有图元见 Prim。不做背景模糊（restyle-v3.md 第 2 节）。

/// [r, g, b, a]，sRGB 0–1。
pub type Color = [f32; 4];
/// [x0, y0, x1, y1]
pub type Rect = [f32; 4];
pub type Point = [f32; 2];

/// 矩形的中心。
pub fn centre(r: Rect) -> Point {
    [(r[0] + r[2]) / 2.0, (r[1] + r[3]) / 2.0]
}

/// 点在不在矩形里（右、下边不算）。点选、悬停、命中都用它。
pub fn contains(r: Rect, p: Point) -> bool {
    p[0] >= r[0] && p[0] < r[2] && p[1] >= r[1] && p[1] < r[3]
}

/// 两个矩形有没有叠在一起（只碰边不算）；gap 是各自往外多算的一圈，视口裁剪留边用。
pub fn overlaps(a: Rect, b: Rect, gap: f32) -> bool {
    a[0] < b[2] + gap && a[2] > b[0] - gap && a[1] < b[3] + gap && a[3] > b[1] - gap
}

pub fn width(r: Rect) -> f32 {
    r[2] - r[0]
}

pub fn height(r: Rect) -> f32 {
    r[3] - r[1]
}

/// 两个矩形的公共部分（不相交时宽或高为负）。
pub fn intersect(a: Rect, b: Rect) -> Rect {
    [a[0].max(b[0]), a[1].max(b[1]), a[2].min(b[2]), a[3].min(b[3])]
}

/// 四边各往里缩 d（负数往外放）。
pub fn inset(r: Rect, d: f32) -> Rect {
    [r[0] + d, r[1] + d, r[2] - d, r[3] - d]
}

/// 把拖出来的对角两点整理成左上、右下。
pub fn norm(r: Rect) -> Rect {
    [r[0].min(r[2]), r[1].min(r[3]), r[0].max(r[2]), r[1].max(r[3])]
}

/// 盖住两个矩形的最小矩形。
pub fn union(a: Rect, b: Rect) -> Rect {
    [a[0].min(b[0]), a[1].min(b[1]), a[2].max(b[2]), a[3].max(b[3])]
}

/// 连续曲率角的圆角矩形（restyle-v3.md 2.10；放在这里是因为它是 Prim::Fill / Clip 的 corner 的定义，渲染器只认 draw）：四个角各一段三次贝塞尔，顺时针从右上角起，每项 [起点, 控制点 1, 控制点 2, 终点]；
/// 相邻两项之间是直边（上一项的终点连到下一项的起点，最后一项连回第一项）。
///
/// 每个角逼近超椭圆 |x|ⁿ + |y|ⁿ = 1（n = 2^k，和 CSS `corner-shape: superellipse(k)` 同一个参数）：两头的切线顺着边，
/// 控制点离起点 a·r，a 取让曲线中点正落在超椭圆 45° 那一点上（a = (8·2^(-1/n) − 4) / 3）。k = 1 时 a = 0.5523，
/// 就是通常的圆弧逼近；k = 2 时 a ≈ 0.91，进弯的地方曲率从接近 0 起，直边接弯角不突变。
///
/// radius 是"看起来和它一样圆的圆弧半径"（主题里的 r_* 都是样张的圆弧值）：同样半径的超椭圆角比圆弧方得多
/// （k = 2、r 16 屏上像 8–10，主人 2026-11-26 要和样张一样圆），所以弯角实际铺开 radius × s，s 让 45° 那一点
/// 离角点和圆弧一样远：s = (1 − 1/√2) / (1 − 2^(−1/n))，k = 1 时 s = 1，k = 2 时 ≈ 1.84。
/// 这样换 k 不用改任何半径；落影（圆弧）、内容区按圆角缩进（slots::inset，同一个 45° 深度）也都和面对得上。
pub fn corner_path(rect: Rect, radius: f32, k: f32) -> [[Point; 4]; 4] {
    let [x0, y0, x1, y1] = rect;
    let n = 2f32.powf(k.max(1.0));
    let s = (1.0 - std::f32::consts::FRAC_1_SQRT_2) / (1.0 - 2f32.powf(-1.0 / n));
    let r = (radius * s).min((x1 - x0) / 2.0).min((y1 - y0) / 2.0).max(0.0);
    let a = ((8.0 * 2f32.powf(-1.0 / n) - 4.0) / 3.0).min(1.0);
    // 每个角：角点、沿边走进来的方向 u、拐出去的方向 v。
    let corners = [([x1, y0], [1.0, 0.0], [0.0, 1.0]), ([x1, y1], [0.0, 1.0], [-1.0, 0.0]), ([x0, y1], [-1.0, 0.0], [0.0, -1.0]), ([x0, y0], [0.0, -1.0], [1.0, 0.0])];
    corners.map(|(c, u, v): (Point, Point, Point)| {
        let at = |du: f32, dv: f32| [c[0] + u[0] * du + v[0] * dv, c[1] + u[1] * du + v[1] * dv];
        [at(-r, 0.0), at(-r * (1.0 - a), 0.0), at(0.0, r * (1.0 - a)), at(0.0, r)]
    })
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
    /// 字形外再用同色描一圈的宽（排版单位，和 size 一样乘 scale）：手写标题加粗。0 = 不描。不改排版宽度。
    /// kb-render 把字形轮廓往外扩这一半宽（圆角）后只填一遍，外形和描一圈相同。
    pub stroke: f32,
    /// 字距（em，乘 size 是每个字后多出的排版单位）：kb-render 交给排版，量字（kb-scene measure.rs 的估算、kb-text Measurer）按同一个值。
    pub tracking: f32,
    /// 行内样式（加粗、斜体、双链的下划线）：text 里的字节范围。编辑页和卡片的字共用这一个机制；空 = 整段一个样。
    pub spans: Vec<Span>,
}

/// 一段行内样式。下划线和删除线用字的颜色、字体自己的位置和粗细；mono 切等宽字体；bg 画圆角底色胶囊（行内代码）。
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct Span {
    pub range: std::ops::Range<usize>,
    pub bold: bool,
    pub italic: bool,
    pub underline: bool,
    pub strike: bool,
    pub mono: bool,
    /// 这段字另用的颜色（sRGB 8 位，含透明度）：编辑页露出的 Markdown 符号画淡（[ui.page_edit] marker）。None = 用整段的字色。
    pub color: Option<[u8; 4]>,
    /// 这段字背后的柔底色（sRGB 8 位，含透明度）：行内代码胶囊。None = 无底色。
    pub bg: Option<[u8; 4]>,
    /// 另一种颜色的下划线（sRGB 8 位，含透明度）：自动认出的关键词，字色本身不变、只在下面一道很淡的墨。None = 没有。
    pub line: Option<[u8; 4]>,
}

#[derive(Clone, Debug)]
pub enum Prim {
    /// 实心圆角矩形。corner 是角形（超椭圆 k，restyle-v3.md 2.10）：1 = 圆弧，大于 1 渲染器按 corner_path 画连续曲率角。
    Fill { rect: Rect, radius: f32, corner: f32, color: Color },
    /// 圆角矩形的标准描边（干净线条时用）。dash 是 [实, 空]（屏幕像素），[0, 0] 是实线：
    /// 虚线也是一个图元（渲染器交给 vello 的描边虚线），不拆成几十段各自一条折线。
    /// corner 同 Fill（选中框跟着卡的角形，marks.rs）；虚线只按圆弧走。
    Stroke { rect: Rect, radius: f32, corner: f32, color: Color, width: f32, dash: [f32; 2] },
    /// 一条折线的标准描边。
    Line { points: Vec<Point>, color: Color, width: f32 },
    /// 实心多边形，可以有多个环（非零环绕规则，反向的环是洞）。铅笔笔触用它画。
    Poly { rings: Vec<Vec<Point>>, color: Color },
    /// 实心多边形，用 Paint 铺（渐变、平铺纹理……）。环的规则同 Poly。
    Area { rings: Vec<Vec<Point>>, paint: Paint },
    /// 模糊阴影（发光就是彩色阴影）。
    Shadow { rect: Rect, radius: f32, blur: f32, color: Color },
    Text(Text),
    /// 位图，铺满 rect、多出的居中裁掉。src 是知识库里的相对路径（kb_domain::media::path 解析好的）；渲染器在后台解码、
    /// 按显示尺寸缩小后缓存，解好之前、文件不在时什么也不画——图位的底色由出图元的人自己先铺。alpha 乘在整张图上（淡入淡出）。
    Image { rect: Rect, src: std::sync::Arc<str>, alpha: f32 },
    /// 裁剪开始：之后的图元只画在这个圆角矩形里，直到配对的 `Unclip`。可以嵌套，必须配对。
    Clip { rect: Rect, radius: f32, corner: f32 },
    Unclip,
    /// 转动开始：之后的图元绕 center 转 angle（弧度），直到配对的 `Unturn`。可以嵌套，必须配对。
    /// 整张卡歪着贴时用：渲染器对整组做一次仿射变换（投影、文字一起转），图元本身不改不展开。
    Turn { center: Point, angle: f32 },
    Unturn,
    /// 透明度层开始（restyle-v3.md 2.7）：之后的图元先画成一组，整组乘 alpha、做一次仿射 transform
    /// （kurbo 的六个系数 [a, b, c, d, e, f]：x' = a·x + c·y + e，y' = b·x + d·y + f），只在 clip（变换前的屏幕像素）里画，
    /// 直到配对的 `Unlayer`。拖起的整块半透明用；只在动画那几百毫秒里出现。可以嵌套，必须配对。
    Layer { clip: Rect, alpha: f32, transform: [f32; 6] },
    Unlayer,
}

/// 填充的铺法。平铺纹理的图案由渲染器按种类生成（算法同实验室），这里只说铺哪种、什么颜色、钉在哪。
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Paint {
    Solid(Color),
    /// 径向渐变：圆心、半径、三个色标（位置 0–1，颜色）。
    Radial { center: Point, radius: f32, stops: [(f32, Color); 3] },
    /// 线性渐变：从 from 到 to，两个色标（位置 0–1，颜色）。编辑页纸底的淡出带用它（正文在纸色里淡掉）。
    Linear { from: Point, to: Point, stops: [(f32, Color); 2] },
    /// 平铺图案：anchor 是图案原点（屏幕像素），scale 是图案的放大倍数。
    Tile { tile: Tile, color: Color, anchor: Point, scale: f32 },
}

/// 平铺图案的种类。
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Tile {
    /// 颗粒，带浓度 0–1（铅笔线）。
    Grain(f32),
    /// 桌面底纹：方格、点阵（带间距，屏幕像素）。
    Grid(f32),
    DotGrid(f32),
    /// 纸纹：一张真实扫描的纸面灰度图（assets/texture/paper-fiber.png），纤维和轻微的明暗不匀。
    /// j 的卡和纸都不铺（restyle-v3.md 1.2）；留给闪卡的封纸（全屏唯一带纸纹的面，ui-redesign.md「材质系统」）。
    Paper,
}

/// paper-fiber.png 的边长（像素）：画纸的人按它把"一块占多少屏幕像素"换成平铺的放大倍数。
/// 写在这里（画的人和渲染器都认识的一处），kb-render 解图时核对。
pub const PAPER_EDGE: u32 = 512;

#[derive(Clone, Debug, Default)]
pub struct DrawList {
    pub background: Color,
    pub items: Vec<Prim>,
}
