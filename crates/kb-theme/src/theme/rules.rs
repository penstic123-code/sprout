//! 各小块规则：波形、浮条、工具条名、镜头、地图、全局、视图、LOD。

use std::collections::HashMap;
use serde::Deserialize;
use crate::Rgba;
use super::*;

/// [wave]：录音卡的波形。
#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct WaveRule {
    /// 一段录音压成几个峰值（探测时算一次，存进缓存；波形就画这么多个点）。
    pub points: f32,
    /// 播放时沿波形走的朱红小点的半径（单位，跟着缩放）。
    pub dot: f32,
    /// 画波形那支笔的宽（单位，跟着缩放）。
    pub pen: f32,
    /// 播放中白板重画的间隔 [最短, 最长]（秒）：按波形一格走多久定，夹在这两个数之间，红点和进度条才跳得顺又不空转。
    pub hop: [f32; 2],
    /// 元信息一行探测到时长时的写法：{kind} 是功能名，{time} 是时长（03:12，满一小时 1:03:12）。没探测到只写功能名。
    pub meta: String,
}

/// [float_bar]：选中物上方的两级浮条（kb-app float_bar/）。每个名字都要在对应的主题表里（加载时核对）：
/// colors 是色板名（卡多一格"跟框走"），faces / headings / sizes 是 [face.*] [heading.*] [text.*]，
/// region_styles 是区域样式（[frame.look.*]，第一格"托盘"= [frame] 本身不用写）。
#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct FloatBar {
    pub colors: Vec<String>,
    pub faces: Vec<String>,
    pub headings: Vec<String>,
    /// 浮条"类型"钮列出的卡片皮肤（[skin.*]，普通 / 引用 / 代码 / 完成）。类型不管标题怎么装饰（那是 headings 的事）。
    pub types: Vec<String>,
    pub sizes: Vec<String>,
    pub region_styles: Vec<String>,
    /// 地图的底纹可选哪几种（位置栏地图下拉里每张地图一排）：都在 `region_styles` 里，名字取那边的；第一种是默认（桌面）。
    pub map_backdrops: Vec<String>,
    /// 旧版类型菜单保留字段（兼容旧主题文件，默认空）。
    #[serde(default)]
    pub kinds: Vec<String>,
    /// 区域浮条"标题"钮列出的封面值（写进区域的 `cover`：`text` 只留大标题、`mark` 荧光笔、`line` 下划线）；名字取 `names.heading` 的前几个，顺序一一对应 `headings`。
    pub frame_headings: Vec<String>,
    /// 字号选项胶囊里的样字。
    pub sample: String,
    /// 选项样卡的色板（中性卡用它，不跟选区的颜色走；默认的便签黄在小样上太淡）。
    pub tint: String,
    /// 卡面面板每行放几格（多了换行）。
    pub face_cols: f32,
    /// 一个选项格多大 [宽, 高]（逻辑像素）：胶囊在上、名字在下。
    pub cell: [f32; 2],
    /// 标题、类型两组的缩样卡（kb-scene mini.rs）。
    pub mini: Mini,
    /// 选项底下的短名字：组名（heading / size / style）→ 按对应名单顺序排的名字（不按名字查：`thick` 这类键名归 check-look V5 管）；
    /// 区域样式在最前多一格"托盘"（不写）；卡面的名字在 [toolbar] faces。
    pub names: HashMap<String, Vec<String>>,
    /// 复制出来错开多少（世界单位，ui-redesign.md「更多 / 右键」）。
    pub dup_offset: f64,
}

impl FloatBar {
    /// 区域样式 look 的短名字（`names.style` 第 0 格是"托盘"，所以名单下标 + 1；加载时已核对数量）。
    pub fn style_name(&self, look: &str) -> &str {
        &self.names["style"][1 + self.region_styles.iter().position(|s| s == look).expect("look 在 region_styles 里（加载时核对）")]
    }
}

/// [float_bar] mini：标题、类型选项的缩样卡（kb-scene mini.rs）：一张真卡（纸、卡面、页签、皮肤装饰、功能记号都是白板上那一份画法）
/// 缩进胶囊，纸上写假字（标题一条粗条、正文几道细线）。长度是卡的尺寸单位（跟着缩样一起缩），比例是占字栏宽的几成。
#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Mini {
    /// 缩样卡多宽（卡的尺寸单位）：越小，装饰在胶囊里越大；高按胶囊的宽高比。
    pub card: f32,
    /// 这两组的选项格 [宽, 高]（逻辑像素），比别的组大，缩样才看得清。
    pub cell: [f32; 2],
    /// 标题条 [占字栏宽的比例, 粗]。
    pub title: [f32; 2],
    /// 大标题（只有标题、居中放大）那一条 [比例, 粗]。
    pub big: [f32; 2],
    /// 正文的细线：每道占字栏宽的比例（几道就写几个）。
    pub lines: Vec<f32>,
    /// 正文细线的粗。
    pub body: f32,
    /// 假字的墨按卡上真字的颜色，再乘这份不透明度 [标题, 正文]。
    pub ink: [f32; 2],
    /// 装饰在缩样里放大几倍（band 和 tag 字号乘它：引号、色带、行号栏和行号缩小后才认得出）。
    pub decor: f32,
}

/// [toolbar]：工具条上的字都是数据。tags：每颗钮的名字（悬停小签，键是钮名）；faces：`[float_bar] faces` 每种卡面在"卡片"钮菜单里的名字
/// （名单本身只在 [float_bar]，这里只给名字；加载时核对每种卡面都有名字）。
#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ToolbarNames {
    pub tags: HashMap<String, String>,
    pub faces: HashMap<String, String>,
}

impl ToolbarNames {
    /// 钮 k 的名字；主题没写就是空串（小签不出）。
    pub fn tag(&self, k: &str) -> &str {
        self.tags.get(k).map_or("", String::as_str)
    }
}

/// [camera]：镜头飞到框时装进露出来的白板，四周留白 fill = [上, 下, 两边]（逻辑像素）。
#[derive(Clone, Copy, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CameraRule {
    pub fill: [f64; 3],
}

/// [map]：一张大地图（design/map.md）。here：位置栏认"在哪块区域里"的门槛——区域包含视口中心、屏上短边不小于视口短边的 here 倍。
#[derive(Clone, Copy, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct MapRule {
    pub here: f32,
}

#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Global {
    pub background: Rgba,
    pub font: String,
    /// 等宽字体（公式、代码槽）。
    pub font_mono: String,
    /// 纸面底纹。
    pub texture: Texture,
    /// 所有圆角面默认的角形（超椭圆 k，NodeStyle.corner 没写时取它）。
    pub corner: f32,
    /// 不在区域里的卡取哪个色板（便利贴的实色、荧光笔）：区域色没有来源时的那一个。
    #[serde(default)]
    pub tint: Option<String>,
    /// 新建便签的颜色（色板名，便签黄）：浮条的颜色可以换成任意色或"跟区域"，这是没人调过时的默认。
    pub sticky: String,
    /// 空标题显示成什么（untitled.rs）。
    pub untitled: crate::Untitled,
    /// 自动认出的关键词（kb-domain mention.rs）下面那道墨有多淡：乘到这段字自己的字色上（深色卡面上照样是"淡的那道"），没有别的颜色和外框。
    pub mention: f32,
}

/// 视口手感。
#[derive(Clone, Copy, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct View {
    pub zoom_min: f64,
    pub zoom_max: f64,
    /// 滚轮一格缩放的指数（每格乘以 e^wheel）。
    pub wheel: f64,
    /// 按一下 - 或 + 缩放的指数（每下乘以 e^key，以窗口中心为准）。
    pub key: f64,
    pub zoom_start: f64,
    /// 跳到一张卡、聚焦一块区域时的读字缩放：跳转不低于它（看得清卡），聚焦放大不超过它（不贴脸）。
    pub reading: f64,
    /// 远看（不是卡片级）时新建东西飞近到的缩放：标签级门槛 `[lod] label_to_card` 的几倍（要在门槛之上才看得到卡）。
    pub create_over: f64,
    /// 触控板像素滚动里一格滚轮折多少像素（浮动小窗的滚轮用格数算）。
    pub wheel_px: f64,
    /// 捏合一次最少乘多少（再捏也不会一下缩没）。
    pub pinch_min: f64,
}

/// 语义缩放的阈值，按屏幕上的缩放比例（design/visual.md）。
#[derive(Clone, Copy, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct LodRule {
    pub label_to_card: f64,
    /// 防止在阈值附近来回跳：往上要过 阈值+h，往下要低于 阈值-h。
    pub hysteresis: f64,
    /// 远看三档（restyle-v3.md 2.8，ui-redesign.md「远看规矩」）按卡片正文在屏上多少像素（逻辑像素）切：
    /// 不小于 middle 是近看（原样缩小）；middle 到 map 是中间档（每张卡还是它自己，正文不画、标题放大，kb-scene glance.rs）；
    /// 小于 map 是地图档（每个区域合成一叠 + 封面，[frame.cover]）。band 是两道门槛的回差（同样是屏上像素）。
    pub middle: f32,
    pub map: f32,
    pub band: f32,
    /// 远看居中标题写在纸宽 title_room[0]、纸高 title_room[1] 里：取整句写得下的最大字号（行数按高），按纸的单位排一次、跟着纸缩放；
    /// 封顶 title_max 是中间档开头（正文屏上 middle）时的屏上字号。字重 title_weight，字形、颜色取这张卡自己的标题。
    pub title_room: [f32; 2],
    pub title_max: f32,
    pub title_weight: f32,
    /// 卡和封面标题屏上最小写到多少逻辑像素（再小停住、省略号收尾，kb-scene glance.rs）。
    pub title_min: f32,
    /// 远看待办卡右上角的勾选图标屏上小于它（逻辑像素）就不画。
    pub badge_min: f32,
    /// 远看的纸短边小于 plain（逻辑像素）只画纸面和影：装饰、边框、页签、纸棱不画（分辨不出，开销却按张数涨）。
    pub plain: f32,
    /// 远看待办卡标题前的方框：边长 check[0] × 标题屏上字号，方框连后面的空占 check[1] × 字号（近看清单的方框跟着第二档字，远看跟着放大的标题）。
    pub check: [f32; 2],
    /// 远看标题底下的标题装饰（荧光笔 / 下划线）的透明度系数：一屏几十张卡时整片色条太闹，比近看淡一些。
    pub mark: f32,
    /// 标题读得出的最小屏上字号（逻辑像素）：卡上标题那块高不够写一行这么大的字就不写；一个框里的卡多半小于它，这个框收成封面（kb-scene walk.rs）。
    pub read: f32,
    /// 纸形的短边小到这么多屏幕像素（逻辑像素）只画一块平涂的面：没有影、棱、字（restyle-v3.md 2.11）。
    pub flat: f32,
    /// 屏上圆角（逻辑像素）小于它就按圆弧画，不走连续曲率角的路径：差别落不满一个像素（restyle-v3.md 2.10）。
    pub corner: f32,
}
