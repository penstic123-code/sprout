//! [stroke]、[brush.<名>]、[deco.<名>]：手绘的样子和手感（design/ink.md）。笔迹粗细是世界单位，跟着白板缩放（矢量）；
//! 采样间距、拟合容差、抖动、橡皮擦和套索是屏幕像素，手感不随缩放变。加一种画笔、一种贴纸都只是加一段主题。

use serde::Deserialize;

use crate::{ColorRef, Rgba};

#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Strokes {
    /// 相邻两个采样点至少隔多远（屏幕像素）。
    pub sample: f32,
    /// 平滑：每个点和前后各几个点取平均。
    pub smooth: f32,
    /// 曲线拟合的容差（屏幕像素）：偏离不到这么多的点去掉，画的时候再按曲线连回去。
    pub tolerance: f32,
    /// 首尾离多近算"圈"（占笔迹外接框对角线的比例）：圈住卡片的笔迹记成语义笔迹。
    pub close: f32,
    /// 形状辅助：偏离标准形状不超过外接框对角线的这个比例就换成标准形状；0 = 关。
    pub snap: f32,
    /// 按住拉直：停住不动这么多秒再松手，这一笔变成直线。
    pub hold: f32,
    /// 贴纸工具只点一下时的大小（世界单位）。
    pub deco_size: f32,
    /// 贴纸工具拖得比 deco_size 的这个比例还短就当成点一下（放默认大小的横条）。
    pub deco_tap: f32,
    /// 箭头头的长度（世界单位，再乘画笔粗细的平方根，粗笔头大一点）和手写字的字号（世界单位）。
    pub arrow: f32,
    pub label: f32,
    /// 笔画在屏上至少多粗（逻辑像素）：远看时笔迹留在原处，细到一根发丝时按这个粗细画，读得出是一笔。
    pub thin: f32,
    /// 手写字的字体（默认指向 token font_hand，风格换 token 就跟着换）。
    pub label_font: String,
    /// 手写字的字重、行高倍数、最宽（字号的倍数）、起点相对笔迹末端（字号的倍数 [右, 下]，负数往上）。
    pub label_weight: f32,
    pub label_line_height: f32,
    pub label_width: f32,
    pub label_at: [f32; 2],
    /// 手写字最多几行（超了省略号收尾）；画面和存为图片量外框用同一个数。
    pub label_lines: f32,
    /// 箭头头两翼离笔画方向的夹角（弧度）。
    pub barb: f32,
    /// 贴纸的墨线透明度下限：配方的透明度再低也不低过它（贴纸的线要读得清）。
    pub deco_alpha_min: f32,
    /// 工具条里画笔、颜色、贴纸的顺序。颜色 "ink" 指画笔自己的颜色，其余是色板名。
    /// 画笔、色板名单不写在主题里：加载时从命令层默认设置的 `[draw]` 填入（load.rs），主题只负责每个名字怎么画。
    #[serde(default)]
    pub brushes: Vec<String>,
    #[serde(default)]
    pub colors: Vec<String>,
    #[serde(default)]
    pub decos: Vec<String>,
    /// 画笔小纸默认摆出的五个常用色（色板名，"ink" = 画笔自己的颜色）；其余颜色和取色器收在"更多颜色"里。
    pub quick: Vec<String>,
    /// 贴纸小纸（kb-app ink_pop.rs）一排放几个，多了折行。
    pub deco_cols: f32,
    /// 贴纸小纸里：高宽比小于 deco_slant 的细长贴纸斜着放，长度取按钮短边的 deco_slant_len 倍；其余取按钮里放得下的 deco_fit 倍。
    pub deco_slant: f32,
    pub deco_slant_len: f32,
    pub deco_fit: f32,
    /// 贴纸里的圆（DecoShape dots）画成几边形：钉头放大到卡那么大也看不出棱。
    pub dot_sides: f32,
    /// 橡皮擦：width 是擦到的半径（屏幕像素），color 是擦过的笔迹淡成的颜色倍数（只用透明度）。
    pub eraser: Ink,
    /// 套索：拖动中的虚线（屏幕像素）。
    pub lasso: Ink,
    /// 画笔小纸的滑杆范围（kb-app ink_pop.rs）：粗细是画笔配方 width 的倍数，透明度乘配方 alpha，橡皮擦是半径（屏幕逻辑像素）。
    /// 用户拖到的值存在设置 `[pen]`（size / opacity / eraser），没存过就是 1、1、eraser.width。
    pub size_range: [f32; 2],
    pub alpha_range: [f32; 2],
    pub eraser_range: [f32; 2],
    /// 调色板（kb-ui palette.rs）：一列一个色源（neutral 是墨那一列，后面是 colors 的色板实色），每列从上到下每个 shade 一格，
    /// 一格 = 色源走一步区域色配方（region.rs `Recipe`）。favorites、recent 是收藏的笔、最近用过的颜色最多几个（主题的数都读成小数，用时取整）。
    pub neutral: Rgba,
    pub shades: Vec<crate::Recipe>,
    pub favorites: f32,
    pub recent: f32,
    /// 套索圈笔迹：落在圈里的点占一条笔迹全部点的比例不小于它才算圈中（0–1）。
    pub lasso_cover: f32,
    /// 存为图片（kb-scene `ink/export.rs`）：比白板上当时的缩放放大几倍、笔迹外框外留多宽的透明边（屏幕逻辑像素，按放大后算）、
    /// 一边最长多少像素（超了就按比例缩小放大倍数，免得超过显卡贴图上限）。
    pub export_scale: f32,
    pub export_pad: f32,
    pub export_max: f32,
    /// 套索圈中的笔迹在白板上的选中光晕（只画在白板，不进导出的图）：贴着笔画、在笔画下面，一圈柔光，同卡片的选中光晕一个色。
    pub halo: Halo,
}

/// 选中笔迹的光晕：reach 是笔画外每边多出的宽（屏幕逻辑像素），一共 layers 层由外到内叠起来（每层是整条光晕色 color 的 1/layers 透明度，越靠近笔画越浓）。
#[derive(Clone, Copy, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Halo {
    pub color: Rgba,
    pub reach: f32,
    pub layers: f32,
}

#[derive(Clone, Copy, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Ink {
    pub color: Rgba,
    pub width: f32,
    /// 虚线 [实, 空]；不写是实线。
    #[serde(default)]
    pub dash: [f32; 2],
}

/// 一种画笔 = 一份笔触配方。kb-scene pencil.rs 的 `brush` 是把它变成图元的唯一地方。
/// 全是数，Copy：一条笔迹带了粗细倍数时，在栈上拷一份改 width 再画，不在每帧的画笔迹路径上分配。
#[derive(Clone, Copy, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Brush {
    pub color: Rgba,
    /// 世界单位。
    pub width: f32,
    /// 整条笔迹的透明度（叠在自己身上不加深）。
    #[serde(default = "one")]
    pub alpha: f32,
    /// 压感对粗细的影响 0–1：0 = 一样粗，1 = 压力 0 时细到没有。
    #[serde(default)]
    pub pressure: f32,
    /// 叠几遍；后几遍各自错开 spread 屏幕像素，透明度每遍乘 fade。
    #[serde(default = "one")]
    pub passes: f32,
    #[serde(default)]
    pub spread: f32,
    #[serde(default = "one")]
    pub fade: f32,
    /// 沿法线的抖动（屏幕像素）和它的波长。
    #[serde(default)]
    pub jitter: f32,
    #[serde(default = "wavelength")]
    pub jitter_wavelength: f32,
    /// 粗细起伏 ±比例，沿线慢慢变；波长是屏幕像素。
    #[serde(default)]
    pub width_var: f32,
    #[serde(default = "width_wavelength")]
    pub width_wavelength: f32,
    /// 颗粒 0–1（铅笔、蜡笔、粉笔）。
    #[serde(default)]
    pub grain: f32,
    /// 虚线 [实, 空]，世界单位；不写是实线。
    #[serde(default)]
    pub dash: [f32; 2],
    #[serde(default)]
    pub cap: Cap,
    /// 压在别的笔迹下面（荧光笔、水彩）。
    #[serde(default)]
    pub under: bool,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Cap {
    #[default]
    Round,
    Flat,
}

/// 一种贴纸：单位框里的矢量配方（x 0–1 沿贴纸横轴，y -0.5–0.5 再乘 aspect），用 brush 指定的画笔画。
#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Deco {
    pub brush: String,
    /// 高宽比：y 坐标乘它。
    #[serde(default = "one")]
    pub aspect: f32,
    /// 开口折线。
    #[serde(default)]
    pub lines: Vec<Vec<[f32; 2]>>,
    /// 闭合形状：铺底色；outline 为真再用画笔描边。
    #[serde(default)]
    pub fills: Vec<Vec<[f32; 2]>>,
    /// 色板名：底色取它的中间色、线取它的线色，换调色板跟着变。不写就用 fill 和画笔的颜色。
    #[serde(default)]
    pub palette: Option<String>,
    #[serde(default)]
    pub fill: Option<Rgba>,
    #[serde(default = "yes")]
    pub outline: bool,
    /// 平涂的色块（纸胶带的底和花纹、图钉头、长尾夹的铁皮、邮票的齿边）：按顺序叠，画在 fills 之后、lines 之前，不描边。
    /// 一块一种颜色，所以和手绘贴纸同一套坐标、同一个入口（paint.rs `deco`），不另起一种"装饰"。
    #[serde(default)]
    pub shapes: Vec<DecoShape>,
    /// 封面图裁剪窗（单位坐标 [x0, y0, x1, y1]，同贴纸坐标系）：传送门有封面图时铺在这一块圆角矩形里。
    #[serde(default)]
    pub window: Option<[f32; 4]>,
}

/// 贴纸里的一块平涂：color 写 "@soft" "@solid" "@line" 之类取色板的那一档（用户选的颜色优先，没选取贴纸的 palette），
/// 或写定的颜色（"$face" 纸白、"$ink" 墨）；alpha 再乘一次（纸胶带半透明）。rings 是闭合多边形，dots 是圆 [x, y, 半径]
/// （半径按横轴长度算，圆不随 aspect 压扁）。
#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct DecoShape {
    pub color: ColorRef,
    #[serde(default = "one")]
    pub alpha: f32,
    #[serde(default)]
    pub rings: Vec<Vec<[f32; 2]>>,
    #[serde(default)]
    pub dots: Vec<[f32; 3]>,
}

fn one() -> f32 {
    1.0
}

fn yes() -> bool {
    true
}

fn wavelength() -> f32 {
    7.0
}

fn width_wavelength() -> f32 {
    60.0
}
