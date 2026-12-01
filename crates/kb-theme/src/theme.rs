//! 主题的结构和"算出最终样式"（design/visual.md）。

use std::{borrow::Cow, collections::HashMap};

use serde::Deserialize;

use crate::{ColorRef, Cx, Elev, Family, Field, NodePatch, NodeStyle, Rgba, TextStyle, TypeRule, style::TextPatch};

#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Theme {
    /// 每次重新加载加一；下游按它丢缓存。不写在文件里。
    #[serde(skip)]
    pub version: u64,
    /// [tokens] 表，留着给区域、实例的覆盖换 "$名字"。
    #[serde(skip)]
    pub tokens: toml::Table,
    pub global: Global,
    pub view: View,
    pub lod: LodRule,
    pub pencil: Pencil,
    pub motion: MotionSet,
    pub state: HashMap<String, NodePatch>,
    pub node: Levels<NodePatch>,
    #[serde(default)]
    pub kind: HashMap<String, Kind>,
    pub skin: HashMap<String, Skin>,
    /// 旧皮肤名 → 现在的皮肤（退役的皮肤，旧库里还写着旧名字）。
    #[serde(default)]
    pub skin_alias: HashMap<String, String>,
    /// 每个色板（含 [palette_alias] 的旧名）算好的一家区域色。主题里只写源色和 [region] 配方，由 load.rs 推出来（region.rs）。
    #[serde(skip)]
    pub palette: HashMap<String, Family>,
    /// [elev.<名>]：成对的高度（棱 + 两层影 + 凹槽），样式里 `elev = "名"` 选一档（restyle-v3.md 1.2）。
    #[serde(default, deserialize_with = "elevs")]
    pub elev: HashMap<String, Elev>,
    /// [face.<名>] [border.<名>] [heading.<名>]：卡面五种、边框三档、标题装饰四种（ui-redesign.md「白板编辑规矩」）。
    /// 每份是一层普通覆盖；样式里 `face = "sticky"` 选一份（Theme::resolve 在那一层先盖上），实例覆盖就靠这三个名字换样子。
    #[serde(default)]
    pub face: HashMap<String, NodePatch>,
    #[serde(default)]
    pub border: HashMap<String, NodePatch>,
    #[serde(default)]
    pub heading: HashMap<String, NodePatch>,
    /// [text.<名>]：字号三档（浮条的"字号"钮，标题 15 / 19 / 23、正文 12 / 14 / 16）。同 face，样式里 `text = "s"` 选一份；没写 = 中档（卡片本来的字号）。
    #[serde(default)]
    pub text: HashMap<String, NodePatch>,
    /// [type]：字距按字号取档（type_rule.rs）。
    #[serde(rename = "type", default)]
    pub type_rule: TypeRule,
    pub layout: LayoutRule,
    pub tree: TreeRule,
    pub edge: Edges,
    /// 按节点状态（draft、merged、superseded……）盖的外观，盖在实例覆盖之后、交互状态之前（design/visual.md 5.2）。
    #[serde(default)]
    pub status: HashMap<String, NodePatch>,
    pub ui: UiTheme,
    /// [recall.*]：闪卡复习页的版面和动作的数（recall.rs）。
    pub recall: crate::RecallRule,
    /// [component.<名>]：组件的样子（卡片底、字；进度条的槽是 fill2、条是 accent、高是 band）；
    /// [component.<名>_<状态>] 盖在上面（例如进度的 progress_verified）。
    #[serde(default)]
    pub component: HashMap<String, NodePatch>,
    pub stroke: crate::Strokes,
    pub photo: Photo,
    /// [brush.<名>]：画笔配方（design/ink.md）。
    pub brush: HashMap<String, crate::Brush>,
    /// [deco.<名>]：贴纸配方。
    #[serde(default)]
    pub deco: HashMap<String, crate::Deco>,
    /// [doodle.<名>]：线描图标（界面图标），加载时已压平。
    #[serde(default)]
    pub doodle: crate::Doodles,
    /// [frame]：枢纽展开的框和收起的卡。
    pub frame: Frame,
    /// [edit]：白板编辑手势的数（吸附、手柄、最小尺寸、框选框、对齐线、尺寸小签；ui-redesign.md「白板编辑规矩」）。
    pub edit: crate::EditRule,
    /// [week]：周历的时段、吸附、版面数（kb-scene components/view/calendar.rs）。
    pub week: crate::WeekRule,
    /// [ai_demo]：演示板画面上的数（ai_demo.rs）。
    pub ai_demo: crate::AiDemoLook,
    /// [frame.look.<名>]：框的皮肤，加载时已和 [frame] 合好（load.rs）；实例覆盖的 `frame` 选哪一套（Theme::frame_for）。
    #[serde(skip)]
    pub frame_looks: HashMap<String, Frame>,
    /// [camera]：相机飞到框时的取景。
    pub camera: CameraRule,
    /// [map]：一张大地图的位置栏。
    pub map: MapRule,
    /// [float_bar]：浮条每颗钮展开后列哪些选项（名字，顺序就是屏上的顺序）。
    pub float_bar: FloatBar,
    /// [toolbar]：白板底部工具条悬停小签上的名字、"卡片"钮样式菜单里各卡面的名字（kb-app toolbar.rs）。
    pub toolbar: ToolbarNames,
    /// [region] 的配方：自选色（"#rrggbb"）现推一家区域色用（`Theme::family`）。
    #[serde(skip)]
    pub recipes: Vec<(String, crate::region::Recipe)>,
    /// [wave]：录音卡的波形（kb-scene skins/wave.rs）和探测时压成几个峰值（kb-app media_probe.rs）。
    pub wave: WaveRule,
}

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
    /// 元信息一行探测到时长时的写法：{kind} 是功能名，{time} 是时长（03:12，满一小时 1:03:12）。没探测到只写功能名。
    pub meta: String,
}

/// [float_bar]：选中物上方的两级浮条（kb-app float_bar/）。每个名字都要在对应的主题表里（加载时核对）：
/// colors 是色板名（卡多一格"跟框走"），faces / borders / headings / sizes 是 [face.*] [border.*] [heading.*] [text.*]，
/// region_styles 是区域样式（[frame.look.*]，第一格"托盘"= [frame] 本身不用写）。
#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct FloatBar {
    pub colors: Vec<String>,
    pub faces: Vec<String>,
    pub borders: Vec<String>,
    pub headings: Vec<String>,
    /// 浮条"装饰"钮列出的卡片皮肤（[skin.*]，无 / 顶色带 / 大引号 / 行号槽 / 数字角标）。
    pub decors: Vec<String>,
    pub sizes: Vec<String>,
    pub region_styles: Vec<String>,
    /// 旧版类型菜单保留字段（兼容旧主题文件，默认空）。
    #[serde(default)]
    pub kinds: Vec<String>,
    /// 框的留白几档（"⋯"里的"留白"点开）：屏上顺序，tier 是命令设置 `[space] pads` 的下标，不写 = 标准。
    pub pads: Vec<PadStep>,
    /// 选项胶囊里的样字：`text` 给字号和区域样式用，`heading` 给标题装饰用（真字写在真装饰下面）。
    pub sample: Samples,
    /// 卡面面板每行放几格（多了换行）。
    pub face_cols: f32,
    /// 一个选项格多大 [宽, 高]（逻辑像素）：胶囊在上、名字在下。
    pub cell: [f32; 2],
    /// 标题装饰那组样字相对部件字号的倍数（"标题"二字放大一点，装饰才看得清）。
    pub heading_scale: f32,
    /// 选项底下的短名字：组名（border / heading / size / style）→ 按对应名单顺序排的名字（不按名字查：`thick` 这类键名归 check-look V5 管）；
    /// 区域样式在最前多一格"托盘"（不写）；卡面的名字在 [toolbar] faces。
    pub names: HashMap<String, Vec<String>>,
    /// 复制出来错开多少（世界单位，ui-redesign.md「更多 / 右键」）。
    pub dup_offset: f64,
}

#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Samples {
    pub text: String,
    pub heading: String,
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

/// 留白的一档：名字和它写进实例的档序号（None = 标准）。
#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PadStep {
    pub label: String,
    /// 主题读数都是小数，档序号在 `tier()` 里取整。
    tier: Option<f32>,
}

impl PadStep {
    pub fn tier(&self) -> Option<u8> {
        self.tier.map(|t| t as u8)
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

/// [frame]：枢纽展开的框和收起的卡（design/space.md 规则 1–3、7；样子归这里，几何在设置 `[space]`）。
/// 展开是一张更大的纸：底色 fill、细线框 stroke（dash 是 [实, 空]，[0, 0] 是实线；hand = false 时框线不抖不出头），
/// 名字写在左上角边线外面（tab）。收起是一张纸盖满框的位置（stack）。fill、stack.back 可以写 "@soft" 之类取分支色板。
/// 尺寸、字号都是屏幕像素，不随缩放。
#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Frame {
    /// 展开的框的圆角（世界单位，跟着白板缩放，同卡）。
    pub radius: f32,
    pub dash: [f32; 2],
    /// 框线：颜色可以写 "@line"（取框的区域色，没有色板取 [global] tint）；宽是屏幕像素，0 = 没有（浅槽不描边）。
    pub stroke: FrameLine,
    pub hand: bool,
    /// 底色：纸色写 "@soft"（取色板），无背景写透明（框只剩边线和名字，展开、收起、远看都不出纸）。
    pub fill: ColorRef,
    /// 没选区域色的框（fill 写的是 "@tray" 这种区域色、框却没有色板）的底色：中性米白的浅槽，不是没有背景。
    pub plain: Rgba,
    /// 展开的框选哪一档高度（[elev.<名>]，只取它的凹槽 well）：浅槽 "sink"（restyle-v3.md 1.12）。
    pub elev: String,
    /// 展开的框的角形（同 NodeStyle.corner）。
    pub corner: f32,
    /// 一道几何墨线压在展开的框上边，名字写在它上面（粗栏线）；宽 0 = 没有。收起的索引卡上那道线是 stack.rule，皮肤自己一起写。
    pub rule: FrameStroke,
    /// 展开的框的名字（屏幕像素）：编辑排版里的小号宋体栏目名；收起的纸叠写不下名字时，纸下的名字也用它（纸上写得下用卡片级的标题字）。
    #[serde(deserialize_with = "crate::style::text_style")]
    pub label: crate::TextStyle,
    pub tab: FrameTab,
    /// 框摊不摊不看框自己多大，只看里面的卡读不读得出（[lod] read，kb-scene walk.rs）。
    /// 屏幕上同时画的卡、目录卡最多几样：再展开就超的框收起，之后不再展开别的框。
    pub budget: f32,
    pub stack: FrameStack,
    /// 封面比例与线图配置（[frame.cover]）。
    pub cover: FrameCover,
    /// 待确认的新主题在白板上圈成员的淡虚线框（[frame.proposal]）。
    pub proposal: FrameProposal,
    /// 材质纹样（白板、黑板、方格纸、横线纸、软木）：画在框底上、卡下面（kb-scene surface.rs）；不写就是平纸。
    #[serde(default, deserialize_with = "crate::style::surface_style")]
    pub surface: crate::SurfaceStyle,
    /// 白板封面模式（实例覆盖 `cover`）：None = 板内首图，Some("text") = 仅文字大标题，Some("files/...") = 自定义大图（frame_for 填）。
    #[serde(skip)]
    pub cover_mode: Option<String>,
    /// 名字签前一枚固定记号（皮肤自带，不是用户挑的封面）：演示板的星芒（[frame.look.ai_demo]）。写了就压过封面线图画在那个位置。
    #[serde(default)]
    pub mark: Option<FrameMark>,
    /// 框自带的经典色档（例如黑板的墨绿 / 炭黑 / 深蓝）：非空时只认这几档，浮条只列这几枚深色。
    #[serde(default)]
    pub shades: Vec<FrameShade>,
}

/// 框皮肤自带的一档预设底色（如黑板的墨绿 / 炭黑 / 深蓝）。
#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct FrameShade {
    pub name: String,
    pub color: Rgba,
}

/// 框皮肤如何响应颜色：固定材质不改色、区域色板与自选色、或仅限自带的几档预设色。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FrameColor {
    Fixed,
    Palette,
    Shades,
}

impl Frame {
    /// 这一款框皮肤是否支持改色、以及支持哪一种调色板（数据驱动，不写死样式名）。
    pub fn color_mode(&self) -> FrameColor {
        if !self.shades.is_empty() {
            FrameColor::Shades
        } else if matches!(self.fill, ColorRef::Slot(_)) || (self.stroke.width > 0.0 && matches!(self.stroke.color, ColorRef::Slot(_))) {
            FrameColor::Palette
        } else {
            FrameColor::Fixed
        }
    }

    /// 解析框底色：自带色档（黑板）只认自己的档名，其余回默认底色；区域色槽在无色板或色板名不认时回 `plain`。
    pub fn resolve_fill(&self, tint: Option<&str>, theme: &Theme) -> Rgba {
        if !self.shades.is_empty() {
            if let Some(t) = tint
                && let Some(s) = self.shades.iter().find(|s| s.name == t)
            {
                return s.color;
            }
            return theme.color(&self.fill, None);
        }
        match (tint, &self.fill) {
            (Some(t), ColorRef::Slot(_)) if theme.family(t).is_some() => theme.color(&self.fill, Some(t)),
            (_, ColorRef::Slot(_)) => self.plain,
            (tint, c) => theme.color(c, tint),
        }
    }

    /// 解析框边线色：区域色槽只在色板有效时取它，否则退回主题默认区域色（避免黑板色档名污染线框）。
    pub fn resolve_stroke(&self, tint: Option<&str>, theme: &Theme) -> Rgba {
        let valid = tint.filter(|t| theme.family(t).is_some()).or(theme.global.tint.as_deref());
        theme.color(&self.stroke.color, valid)
    }
}

/// 皮肤自带的名字签记号：[doodle] 名 + 线色（大小同封面线图 tab.glyph）。
#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct FrameMark {
    pub glyph: String,
    pub color: Rgba,
}

/// 提议的虚线框：线（stroke，dash 是 [实, 空]）、圆角，pad 是离成员外沿多远（屏幕像素）。
#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct FrameProposal {
    pub stroke: FrameStroke,
    pub dash: [f32; 2],
    pub radius: f32,
    pub pad: f32,
}

/// 区域名签（主人 2026-12-01 选样 D）：一张小白纸签写着名字，柔影托起、微微歪着，签顶中间一段半透明胶带"贴"在白板上。
/// 都跟着名字的字号缩放（世界单位）：pad = [离框左边, 字的顶边离上边]，gap = 记号和名字之间的空。
#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct FrameTab {
    pub pad: [f32; 2],
    pub gap: f32,
    /// 挑过封面线图时，名字前那枚线图的边长（世界单位）。
    pub glyph: f32,
    /// 签的纸：back 纸色，back_pad = [左右, 上下] 多出的边，back_radius 圆角，elev 落影（[elev.*] 名），tilt 整张签歪几度（顺时针为正）。
    pub back: Rgba,
    pub back_pad: [f32; 2],
    pub back_radius: f32,
    pub elev: String,
    pub tilt: f32,
    /// 胶带：tape = [宽, 高]，骑在签的上边线正中；颜色是区域实色乘 tape_alpha，没有区域色时用 tape_plain；tape_tilt 胶带自己再歪几度。
    pub tape: [f32; 2],
    pub tape_alpha: f32,
    pub tape_plain: Rgba,
    pub tape_tilt: f32,
}

/// 封面图占纸高比例与名字签线图配置（[frame.cover]）。
#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct FrameCover {
    pub top: f32,
    pub glyphs: Vec<String>,
    pub glyph: f32,
}

/// [photo]：图解不开（文件不在、坏图，kb-render 报的）时照片卡近看图位里的占位：居中一枚线图 glyph（[doodle.<名>]），
/// 边长 size、线宽 width（屏幕像素），颜色 color。远看的照片卡这时退回纸 + 标题（kb-scene glance.rs）。
#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Photo {
    pub glyph: String,
    pub size: f32,
    pub width: f32,
    pub color: Rgba,
}

/// 框线：颜色可以引区域色（画的时候按框的色板取）。
#[derive(Clone, Copy, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct FrameLine {
    pub color: ColorRef,
    pub width: f32,
}

#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct FrameStack {
    /// 封面照的占位色：图还在后台解、没到手时先铺这一块（同照片卡的空图位）。
    pub photo_fill: Rgba,
}

#[derive(Clone, Copy, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct FrameStroke {
    pub color: Rgba,
    pub width: f32,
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

/// 桌面底纹：钉在世界坐标上。方格、点阵随缩放在一倍到两倍间循环。
#[derive(Clone, Copy, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Texture {
    pub kind: TextureKind,
    pub color: Rgba,
    /// 方格、点阵的间距（屏幕像素）。
    pub spacing: f32,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TextureKind {
    None,
    Grid,
    Dots,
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

/// 铅笔笔触（作用于边框和连线）。形状本身严格标准，手绘感只来自线条怎么画。
/// 偏移、抖动、出头都是屏幕像素；全部为 0（passes ≤ 1）就是干净的标准线。
#[derive(Clone, Copy, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Pencil {
    /// 画几遍细线（1–3）。
    pub passes: f32,
    /// 每遍的固定错位，最大值。
    pub offset: f32,
    /// 后一遍的透明度是前一遍乘以 fade。
    pub fade: f32,
    /// 沿法线的细小抖动幅度。
    pub jitter: f32,
    /// 抖动的波长，单位跟形状自己的尺寸走（卡片是世界单位，点和标签是屏幕像素），缩放时纹路不变。
    pub jitter_wavelength: f32,
    /// 线宽沿路径平滑变化的比例（0.15 = ±15%）。
    pub width_var: f32,
    pub width_wavelength: f32,
    /// 直线在尖角处出头多少。
    pub overshoot: f32,
    /// 沿线取样的间距。
    pub step: f32,
    /// 起笔、收笔变细的比例：0 不收，1 收到尖。闭合形状和虚线的每一段也是"一笔"。
    #[serde(default)]
    pub taper: f32,
    /// 颗粒：线条透明度乘一张平铺的噪声，0 没有，1 最淡处透明。
    pub grain: f32,
    /// 马克笔一笔落在一行字的哪里：[从行高的几成起, 占行高几成]，聊天粗体下的宽带。
    #[serde(default)]
    pub marker: [f32; 2],
    /// [pencil.brush]："画的线"（插画、清单的方框和勾、想法卡标题下那一笔）的笔压。上面那组是几何线
    /// （纸边、框、控件），干净；两类线分开，框才不会跟着抖（visual-language.md「线」）。
    #[serde(default)]
    pub brush: Brushwork,
}

/// 画的线的笔压：粗细起伏、首尾收细、一点点抖动。几何线那组的其余字段（step、grain）照用。
#[derive(Clone, Copy, Debug, Default, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Brushwork {
    pub jitter: f32,
    pub jitter_wavelength: f32,
    pub width_var: f32,
    pub width_wavelength: f32,
    pub overshoot: f32,
    pub taper: f32,
}

impl Pencil {
    /// 画的线用的笔：几何线这支笔换上 [pencil.brush] 的笔压。
    pub fn drawn(&self) -> Pencil {
        let b = self.brush;
        Pencil { jitter: b.jitter, jitter_wavelength: b.jitter_wavelength, width_var: b.width_var, width_wavelength: b.width_wavelength, overshoot: b.overshoot, taper: b.taper, passes: 1.0, ..*self }
    }

    pub fn is_clean(&self) -> bool {
        self.passes <= 1.0 && self.jitter == 0.0 && self.width_var == 0.0 && self.overshoot == 0.0 && self.taper == 0.0
    }
}

/// [motion]：按时长走的过渡（[motion] 下直接写名字）和 [motion.spring.<名>] 的弹簧。
#[derive(Clone, Debug, Deserialize)]
pub struct MotionSet {
    pub spring: HashMap<String, Spring>,
    #[serde(flatten)]
    pub transitions: HashMap<String, Transition>,
}

/// [motion.spring.<名>]：带速度的弹簧（kb-motion spring.rs）。几组：open、zoom、play，外加退路 default。
#[derive(Clone, Copy, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Spring {
    /// 劲度：越大越快到。
    pub stiffness: f32,
    /// 阻尼比：小于 1 会轻轻回弹，1 刚好不回弹。
    pub damping: f32,
    /// 离终点这么近且速度小于它的 10 倍就算到了（和这根弹簧的量同单位）。
    pub rest: f32,
}

impl Theme {
    /// 弹簧参数；写错或缺的名字退回 [motion.spring.default]（和 `transition` 同一个规矩），不 panic。
    pub fn spring(&self, name: &str) -> Spring {
        self.motion.spring.get(name).or_else(|| self.motion.spring.get("default")).copied().expect("[motion.spring.default] 必须有")
    }
}

#[derive(Clone, Copy, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Transition {
    pub ms: f32,
    pub ease: Ease,
}

impl Transition {
    /// 时长换成秒（界面时钟是秒；只当等待时长用的项，比如悬停签的 tag_delay，就读这个）。
    pub fn secs(&self) -> f64 {
        f64::from(self.ms) / 1000.0
    }
}

/// 缓动。主题里写名字：内置的几条旧曲线，或 [ease] 里的一条三次贝塞尔（加载时已换成控制点，load.rs）。
/// 解曲线在 kb-motion ease.rs。
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Ease {
    Linear,
    OutQuad,
    OutCubic,
    InOutCubic,
    /// CSS cubic-bezier(x1, y1, x2, y2)。
    Bezier([f32; 4]),
}

impl<'de> Deserialize<'de> for Ease {
    fn deserialize<D: serde::Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        #[derive(Deserialize)]
        #[serde(untagged)]
        enum Raw {
            Name(String),
            Points([f32; 4]),
        }
        Ok(match Raw::deserialize(d)? {
            Raw::Points(p) => Ease::Bezier(p),
            Raw::Name(n) => match n.as_str() {
                "linear" => Ease::Linear,
                "out_quad" => Ease::OutQuad,
                "out_cubic" => Ease::OutCubic,
                "in_out_cubic" => Ease::InOutCubic,
                _ => return Err(serde::de::Error::custom(format!("没有这条缓动: {n}（[ease] 里也没有）"))),
            },
        })
    }
}

/// [elev.<名>] 每段是一份覆盖（四项都可以不写，不写的是没有），读的时候就算成完整的一档。
fn elevs<'de, D: serde::Deserializer<'de>>(d: D) -> Result<HashMap<String, Elev>, D::Error> {
    let raw = HashMap::<String, crate::style::ElevPatch>::deserialize(d)?;
    Ok(raw.into_iter().map(|(k, p)| (k, crate::style::full(&p))).collect())
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Lod {
    Label,
    Card,
}

#[derive(Clone, Debug, Default, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Levels<T> {
    pub label: T,
    pub card: T,
}

impl<T> Levels<T> {
    pub fn get(&self, lod: Lod) -> &T {
        match lod {
            Lod::Label => &self.label,
            Lod::Card => &self.card,
        }
    }
}

/// 一种功能（design/visual.md）：显示名（样式墙、调色盘里的名字）、默认穿哪套皮肤，
/// 也可以带三级覆盖（例如问题卡的虚线），盖在皮肤上面。
#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Kind {
    pub name: Option<String>,
    pub skin: String,
    #[serde(default)]
    pub label: Option<NodePatch>,
    #[serde(default)]
    pub card: Option<NodePatch>,
}

/// 一套皮肤：装饰、内容槽排法、对齐、三级缩放的样子。全部是主题数据。
/// 主体永远是标准圆角矩形，圆角超过短边一半就是胶囊或圆，所以没有单独的"形状"字段。
#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Skin {
    /// 面板、样式墙里显示的名字。
    pub name: Option<String>,
    #[serde(default)]
    pub decor: Vec<Decor>,
    #[serde(default)]
    pub align: Align,
    /// 内容槽从上往下的顺序；放不下从后往前丢。
    pub slots: Vec<Part>,
    /// 页脚一行从左到右排哪几样（slots 里有 "foot" 才排）；"spring" 之后的靠右。
    #[serde(default)]
    pub foot: Vec<FootPart>,
    /// 图片槽铺满其余槽排完剩下的高（照片：实例尺寸按画面比例定，图就正好是那个比例）；默认按宽的固定比例。
    #[serde(default)]
    pub grow: bool,
    /// 标签级也画图（照片在远一点时仍是照片，design/canvas-objects.md「三种新对象的样子」）；默认只有卡片级画图。
    #[serde(default)]
    pub far_image: bool,
    /// 满版照片（restyle-v3.md 2.4）：图片槽不留内边距，铺满卡的上部、裁进卡的圆角，下面的槽照常留边。
    #[serde(default)]
    pub bleed: bool,
    /// 功能记号：纸角上一枚贴纸（问题的问号、想法的灯泡、来源的书签……），中间档一眼认出是哪种卡；不写就没有。
    #[serde(default)]
    pub mark: Option<Mark>,
    #[serde(default)]
    pub label: Option<NodePatch>,
    #[serde(default)]
    pub card: Option<NodePatch>,
}

/// 皮肤的功能记号（[skin.*] mark，kb-scene skins/mark.rs 画）：用哪枚贴纸（[deco.<名>]，和手绘贴纸同一份配方、同一个画法），
/// 宽多少（纸的尺寸单位，高 = 宽 × 贴纸的 aspect），贴纸框的右上角离纸的右上角多远（[往左, 往下]，负数探出纸边，书签挂在纸顶上）。
/// 跟着纸缩放；纸小到只画纸面（[lod] plain）时和别的装饰一起不画。
#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Mark {
    pub deco: String,
    pub size: f32,
    pub at: [f32; 2],
}

/// 装饰图元，每种在 kb-scene/src/skins/ 下一个文件（rule.rs 一个文件管两种短横）。尺寸取样式字段 band。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Decor {
    Backs,
    Band,
    Gutter,
    QuoteMark,
    /// 待办卡右上角的大数字：做完的数 + "/ 全部"。
    Numeral,
    /// 录音卡：内容区下面一条画的线描出波形（高 band），下面一行元信息"录音 · 时长"；播放时一颗朱红小点沿波形走。
    Wave,
    /// 大标题占满（T7）：卡面上只居中放大显示标题（走 glance 标题排版），正文打开卡片才看。
    TitleFill,
}

/// 内容槽怎么对齐：从左上排起，还是整体居中（胶囊、圆、徽章）。
#[derive(Clone, Copy, Debug, Default, PartialEq, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Align {
    #[default]
    Start,
    Center,
}

/// 内容槽。功能提供内容，皮肤决定排哪些、按什么顺序。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Part {
    Title,
    Sub,
    Image,
    Items,
    Formula,
    Body,
    Source,
    Count,
    /// 一道粗墨横线（样式 rule），排在哪两槽之间就把卡分成上下两块：版面的骨架。
    Rule,
    /// 页脚：钉在纸底的一行，排皮肤 foot 写的那几样；一样有内容的都没有就不占地方。
    Foot,
}

/// 页脚一行里的一样（样张 j 卡底那一行，像 CSS 的一行 flex）。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum FootPart {
    /// 出处（来源卡的网址、想法卡的"在哪想到"）。
    Source,
    /// 标题（照片卡：图下面一行写名字）。
    Title,
    /// 写着的日期（"月.日"）。
    Date,
    /// 链接图标 + 这张卡连着的关系线条数（不含包含）；0 条不画。
    Links,
    /// 撑开：后面的几样靠右。
    Spring,
    /// 功能名（笔记不写）：点它开"类型"菜单。
    Kind,
    /// "⋯"：只在这一行有别的内容时跟着出。
    More,
}

/// 自绘控件的外观（design/visual.md）。每个部件（button、tab、menu……）是一份和节点同样的样式字段，
/// 状态（hover、press、selected、focus、disabled）写在 [ui.state.*]，盖在部件上面；
/// 某个部件对某个状态有不同的样子，就写 [ui.<部件>_<状态>]（例如 tab_selected）。
/// 不直接用 [state.*]：那组是给画布节点的（悬停上浮、投影），按钮不该跟着浮起来。
/// [ui.page]、[ui.page_text]、[ui.page_print]、[ui.page_edit] 不是控件部件，是编辑页的版面（page.rs），单独成字段，[ui.focus]、[ui.focus_text] 同样（聚焦看）；[ui.me] 同样是个人页的版面（me.rs），[ui.read] 是书架和阅读页的（read.rs）。
#[derive(Clone, Debug, Deserialize)]
pub struct UiTheme {
    pub state: HashMap<String, NodePatch>,
    pub page: crate::PageRule,
    pub page_text: crate::PageText,
    pub page_print: crate::PagePrint,
    pub page_edit: crate::PageEdit,
    /// [ui.focus]、[ui.focus_text]：聚焦看（page.rs）。
    pub focus: crate::FocusRule,
    pub focus_text: crate::PageText,
    /// [ui.play]：播放（page.rs）。
    pub play: crate::PlayRule,
    /// [ui.search_at]：搜索面板摆在哪（离窗口顶占窗口高的几分之几）。
    pub search_at: crate::SearchAt,
    /// [ui.me]：个人页的版面数（me.rs）。
    pub me: crate::MeRule,
    /// [ui.read]：书架和阅读页的版面数、书上标记（read.rs）。
    pub read: crate::ReadRule,
    /// [ui.chat_width]：聊天面板的宽度范围、边缘抓手（chat.rs）。
    pub chat_width: crate::ChatWidth,
    /// [ui.window]：浮动小窗的尺寸、留白、抓手和蒙层（window.rs）。
    pub window: crate::WindowRule,
    #[serde(flatten)]
    pub parts: HashMap<String, NodePatch>,
}

/// 一个节点此刻该长什么样：合并好的样式 + 它穿的皮肤。
pub struct Look<'a> {
    pub style: NodeStyle,
    pub skin: &'a Skin,
}

/// 一种关系的连线。宽度、箭头、虚线都是屏幕像素。
#[derive(Clone, Copy, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct EdgeStyle {
    pub color: Rgba,
    pub width: f32,
    /// 终点箭头两翼的长度（屏幕像素），0 不画。
    pub arrow: f32,
    /// 两端实心圆点的半径（屏幕像素），0 不画。
    #[serde(default)]
    pub dot: f32,
    /// 虚线 [实, 空]；不写是实线。
    #[serde(default)]
    pub dash: [f32; 2],
    /// 连线预算里的排序权重：越大越先画（同为"和选中无关、没确认"时比它）。
    #[serde(default = "one")]
    pub weight: f32,
}

fn one() -> f32 {
    1.0
}

/// [layout]：布局算法用的尺度（世界单位）。
#[derive(Clone, Copy, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct LayoutRule {
    /// 两张相邻的卡之间想要的距离：力导向的理想边长、聚焦一圈的间距。
    pub spacing: f64,
    /// 树形摆放（演示库）相邻两格的步长 [横, 竖]：横向要让标签级（屏幕像素固定）的胶囊在最小缩放下也不相碰。
    pub tree: [f64; 2],
}

/// [tree]：树的配色（design/visual.md「树的配色」）。每个顶层分支按顺序取一个色板，后代继承；
/// 中心主题 / 分支 / 后代各一层差异，盖在区域覆盖之后、实例覆盖之前。
#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct TreeRule {
    pub tints: Vec<String>,
    pub root: TreeRole,
    pub branch: TreeRole,
    pub leaf: TreeRole,
}

/// 一种位置在两级上各自的差异（只换色板时什么都不用写）。
#[derive(Clone, Debug, Default, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct TreeRole {
    pub label: NodePatch,
    pub card: NodePatch,
}

impl TreeRole {
    pub fn get(&self, lod: Lod) -> &NodePatch {
        match lod {
            Lod::Label => &self.label,
            Lod::Card => &self.card,
        }
    }
}

/// [edge]：预算、聚合线，和每种关系一段 [edge.<名>]。
/// 语义关系先找 [edge.<关系类型>]（supports、contradicts……），没有再用 [edge.semantic]。
#[derive(Clone, Debug, Deserialize)]
pub struct Edges {
    /// 屏幕上同时画的连线上限；超出的聚合成带计数的粗线。
    pub budget: f32,
    /// 鼠标离建议线多近（屏幕像素）算悬停在线上，出确认 / 拒绝按钮。
    pub hover: f32,
    /// R7 悬停延迟（秒）：指针停在卡或区域上满这么久才激活悬停关系，扫过不闪。
    pub hover_delay: f32,
    /// R7 选中或激活悬停对象时，无关连线的透明度系数。
    pub dim_alpha: f32,
    /// R7 屏外关系的边缘短线长度（逻辑像素）。
    pub edge_stub: f32,
    /// R7 屏外短线终点与去处签离视口边的留白（逻辑像素）。
    pub edge_margin: f32,
    /// 折线拐角的圆角半径、没有后台走法时拐弯处离终点多远（世界单位，跟着缩放）。
    pub corner: f32,
    pub stub: f32,
    /// 直角线绕开同空间别的纸（kb-scene channel.rs，局部单位）：离纸边空多少、每拐一次弯折合多长、同一段空隙里几条线并排的间距；
    /// 一条线的范围里多过 crowd 张纸就不绕（后台算不起），直连压在纸下。
    pub clear: f32,
    pub turn: f32,
    pub lane: f32,
    pub crowd: f32,
    /// 线上的批注（小号宋体，画在线的中点，底下垫一块桌面色盖住线）：字体、字号（世界单位，跟着缩放）、字重、行高、颜色；
    /// 折算到屏幕上小于 note_min（屏幕像素）就不画；最宽 note_width、衬底四周多出的边是行高多出的那半。
    pub note_font: String,
    pub note_size: f32,
    pub note_weight: f32,
    pub note_line: f32,
    pub note_color: Rgba,
    pub note_min: f32,
    pub note_width: f32,
    /// 连接点（悬停的卡四边中点的小墨点）：半径（屏幕像素）、颜色、鼠标离它多近算按在上面（屏幕像素）。
    pub anchor_radius: f32,
    pub anchor_color: Rgba,
    pub anchor_hit: f32,
    /// 弯线的把手（design/line-bend.md）：鼠标靠近线中点时出的小墨点，半径（屏幕像素）、颜色、鼠标离它多近算按在上面（屏幕像素）。
    pub handle_radius: f32,
    pub handle_color: Rgba,
    pub handle_hit: f32,
    /// 从连接点拖线时的预览线：连接点的颜色乘 ghost_alpha、线宽（屏幕像素）。
    pub ghost_alpha: f32,
    pub ghost_width: f32,
    pub bundle: Bundle,
    /// 远看（中间档、地图档）所有线换成的墨色和粗细（屏幕像素，不比近看粗）；合并线不按条数加深（kb-scene board/edges.rs）。
    pub far: FrameStroke,
    /// [edge.status.<名>]：关系状态（suggested……）盖在类型样式上的差异；confirmed 不用写。
    #[serde(default)]
    pub status: HashMap<String, EdgeStatus>,
    #[serde(flatten)]
    pub kinds: HashMap<String, EdgeStyle>,
}

/// 状态差异：颜色透明度乘上 alpha，虚线换成 dash（[0, 0] = 沿用类型的）。
#[derive(Clone, Copy, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct EdgeStatus {
    pub alpha: f32,
    #[serde(default)]
    pub dash: [f32; 2],
}

impl Edges {
    /// kind 是四种关系的名字，sub 是语义关系的类型。
    pub fn style(&self, kind: &str, sub: Option<&str>) -> Option<&EdgeStyle> {
        sub.and_then(|s| self.kinds.get(s)).or_else(|| self.kinds.get(kind))
    }

    /// 类型样式再盖上状态（status 是 `RelationStatus::word`）。
    pub fn styled(&self, kind: &str, sub: Option<&str>, status: &str) -> Option<EdgeStyle> {
        let mut s = *self.style(kind, sub)?;
        if let Some(st) = self.status.get(status) {
            s.color.0[3] *= st.alpha;
            if st.dash[0] + st.dash[1] > 0.0 {
                s.dash = st.dash;
            }
        }
        Some(s)
    }
}

/// 合并连线（design/space.md 规则 4）：一个空间里两个子项之间的关系合成一条细的钢笔墨线（[pencil.brush] 的笔性），不写数字。
/// 粗细不随条数变（变粗就成了管子）；条数多只是墨深一点。
#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Bundle {
    /// 一条时的墨色（深墨，几乎不透明）。
    pub color: Rgba,
    /// 线宽（屏幕像素），和关系线同一档细。
    pub width: f32,
    /// 条数每翻一倍，墨的透明度加多少（到 1 为止）。
    pub deepen: f32,
    /// 连线预算里的排序权重（同关系线的 `weight`）。
    pub weight: f32,
}

impl Theme {
    /// 某一级上节点的样子。皮肤：功能的默认 → 区域 → 实例，后者盖前者（design/visual.md）。
    /// 样式层的顺序（design/visual.md）：全局 [node.<lod>] → 皮肤 [skin.<名>.<lod>] → 功能 [kind.<名>.<lod>]
    /// → base（区域覆盖、树的配色）→ 实例覆盖 → 节点状态 [status.<名>] → 各个交互状态（hover……）。
    /// status 是节点状态名（draft……），按 [status.<名>] 盖在实例覆盖之后。
    pub fn look(&self, lod: Lod, kind: &str, base: &[&NodePatch], instance: Option<&NodePatch>, status: Option<&str>, states: &[&str]) -> Look<'_> {
        let chosen = base.iter().copied().chain(instance).filter_map(|p| p.skin.as_deref()).last();
        let default = self.kind.get(kind).map(|k| k.skin.as_str());
        // 写错的皮肤名不报错（退役的旧名先按 skin_alias 换），退回功能的默认皮肤，再退回 card（load 时已保证 card 存在）。
        let skin = [chosen, default, Some("card")]
            .into_iter()
            .flatten()
            .find_map(|n| self.skin.get(self.skin_alias.get(n).map_or(n, String::as_str)))
            .expect("主题里有 card 皮肤");
        let skin_layer = levels(lod, &skin.label, &skin.card);
        let kind_layer = self.kind.get(kind).and_then(|k| levels(lod, &k.label, &k.card));
        let status = status.and_then(|s| self.status.get(s));
        // 最底下垫一层 [global] tint：不在区域里的卡（没有一层写色板）的便利贴、荧光笔仍有一个区域色可取。只给白板的节点，控件不垫。
        let fallback = NodePatch { tint: self.global.tint.clone(), ..NodePatch::default() };
        let layers = [Some(&fallback), Some(self.node.get(lod)), skin_layer, kind_layer]
            .into_iter()
            .flatten()
            .chain(base.iter().copied())
            .chain([instance, status].into_iter().flatten())
            .chain(states.iter().filter_map(|s| self.state.get(*s)));
        let mut style = self.resolve(layers);
        // 卡片显式选了纸色（instance.tint）：
        // 1) 普通卡面与纸纹卡面（plain / grid / lined / index / dots）直接把纸底色染成淡彩 @tint；
        // 2) 若未单独设 hl_tint，标题荧光笔 / 下划线 / 页签仍跟区域/默认色走，不随纸色乱变。
        if let Some(inst_tint) = instance.and_then(|i| i.tint.as_deref()) {
            let face = base.iter().copied().chain(instance).filter_map(|p| p.face.as_deref()).last().unwrap_or("plain");
            if matches!(face, "plain" | "grid" | "lined" | "index" | "dots")
                && let Some(c) = self.family(inst_tint).and_then(|f| f.get("tint"))
            {
                style.fill = c;
            }
            let has_hl_tint = base.iter().copied().chain(instance).any(|p| p.hl_tint.is_some());
            if !has_hl_tint {
                let base_tint = [Some(&fallback)]
                    .into_iter()
                    .flatten()
                    .chain(base.iter().copied())
                    .filter_map(|p| p.tint.as_deref())
                    .last();
                if let Some(hl_fam) = base_tint.and_then(|t| self.family(t)) {
                    if style.hl.mark.0[3] > 0.0
                        && let Some(c) = hl_fam.get("mark")
                    {
                        style.hl.mark = c;
                    }
                    if (style.hl.line > 0.0 || style.hl.tab[0] > 0.0)
                        && let Some(c) = hl_fam.get("solid")
                    {
                        style.hl.color = c;
                    }
                }
            }
        }
        Look { style, skin }
    }

    /// 同一个合并函数，后者盖前者。先找出最终的色板（任何一层都可能写 tint），再逐层盖。
    pub fn resolve<'a>(&self, layers: impl Iterator<Item = &'a NodePatch> + Clone) -> NodeStyle {
        let tint = layers.clone().filter_map(|l| l.tint.as_deref()).last();
        let family = tint.and_then(|t| self.family(t));
        let cx = Cx { palette: family.as_deref() };
        // 没写不透明度、缩放的部件就是原样画出来：缺省是 1，不是 0（0 会整块消失）。
        let mut style = NodeStyle { corner: self.global.corner, opacity: 1.0, scale: 1.0, ..NodeStyle::default() };
        for layer in layers.clone() {
            self.layer(&mut style, layer, &cx);
        }
        // 标题装饰单独挑了色（hl_tint）：只改荧光笔 / 下划线 / 页签的颜色，不影响卡面颜色。
        if let Some(hl_fam) = layers.clone().filter_map(|l| l.hl_tint.as_deref()).last().and_then(|t| self.family(t)) {
            if style.hl.mark.0[3] > 0.0
                && let Some(c) = hl_fam.get("mark")
            {
                style.hl.mark = c;
            }
            if (style.hl.line > 0.0 || style.hl.tab[0] > 0.0)
                && let Some(c) = hl_fam.get("solid")
            {
                style.hl.color = c;
            }
        }
        // 字距：哪一层都没写的，按最终字号取 [type] 的档。
        let written = |pick: fn(&NodePatch) -> &Option<TextPatch>| layers.clone().any(|l| pick(l).as_ref().is_some_and(|t| t.tracking.is_some()));
        let by_rule = |t: &mut TextStyle, written: bool| {
            if !written {
                t.tracking = self.type_rule.tracking(t.size);
            }
        };
        by_rule(&mut style.title, written(|l| &l.title));
        by_rule(&mut style.body, written(|l| &l.body));
        by_rule(&mut style.tag, written(|l| &l.tag));
        by_rule(&mut style.minor, written(|l| &l.minor));
        // 画的地方只读 color：淡掉的比例在这里乘进去一次，不用每种皮肤各乘一遍。
        style.stroke.color.0[3] *= 1.0 - style.stroke.fade;
        style
    }

    /// 盖一层：先盖它选的那一档高度、那一份卡面 / 边框 / 标题装饰 / 字号（同层卡面在前、标题装饰在后：显式指定的标题装饰永远拥有最终优先权；跨层时实例 `face = "sticky"` 仍盖掉基础 `node.card` 的默认荧光笔），再盖这一层自己写的字段。
    fn layer(&self, style: &mut NodeStyle, layer: &NodePatch, cx: &Cx) {
        if let Some(e) = layer.elev.as_deref().and_then(|n| self.elev.get(n)) {
            (style.bevel, style.shadow, style.shadow2, style.well) = (e.bevel, e.shadow, e.shadow2, e.well);
        }
        let picked = [(&layer.face, &self.face), (&layer.border, &self.border), (&layer.heading, &self.heading), (&layer.text, &self.text)];
        for p in picked.into_iter().filter_map(|(name, map)| map.get(name.as_deref()?)) {
            self.layer(style, p, cx);
        }
        style.apply(layer, cx);
    }

    /// 某个控件部件在若干状态下的样子。层的顺序：部件 → 通用状态 → 这个部件自己的状态 [ui.<部件>_<s>]；
    /// states 里靠后的状态盖前面的。
    ///
    /// 通用状态按部件自己写的高度（elev）挑一份：有 [ui.state.<s>_<高度>] 就用它，没有用 [ui.state.<s>]。
    /// 所以凸起的小件（elev = "ctl"）悬停抬一档、按下贴回，墨色钮（"ink"）按下只剩棱，平放的行照旧只垫一层，
    /// 每种只在主题里写一次，部件不用各写一遍（restyle-v3.md 1.7）。
    pub fn ui_style(&self, part: &str, states: &[&str]) -> NodeStyle {
        let base = self.ui.parts.get(part);
        debug_assert!(base.is_some(), "主题没有部件 [ui.{part}]（部件名写错了？登记在 kb-ui parts.rs）");
        let family = base.and_then(|p| p.elev.as_deref());
        let common = |s: &str| family.and_then(|f| self.ui.state.get(&format!("{s}_{f}"))).or_else(|| self.ui.state.get(s));
        let own: Vec<String> = states.iter().map(|s| format!("{part}_{s}")).collect();
        let layers = base
            .into_iter()
            .chain(states.iter().filter_map(|s| common(s)))
            .chain(own.iter().filter_map(|k| self.ui.parts.get(k)));
        self.resolve(layers)
    }

    /// 一种组件在某个状态下的样子：[component.<kind>] → [component.<kind>_<state>]。
    pub fn component_style(&self, kind: &str, state: &str) -> NodeStyle {
        let own = format!("{kind}_{state}");
        self.resolve(self.component.get(kind).into_iter().chain(self.component.get(&own)))
    }

    /// 主题里的一格颜色：写死的直接用；"@soft" 之类按色板名 tint 取，没有色板是透明。
    pub fn color(&self, c: &ColorRef, tint: Option<&str>) -> Rgba {
        let mut v = Rgba::default();
        v.apply(c, &Cx { palette: tint.and_then(|t| self.family(t)).as_deref() });
        v
    }

    /// 色板名 → 一家区域色。"#rrggbb" 是用户在浮条调色板里自选的色：按同一份 [region] 配方现推一家（唯一的推导函数，region.rs）。
    pub fn family(&self, name: &str) -> Option<Cow<'_, Family>> {
        match self.palette.get(name) {
            Some(f) => Some(Cow::Borrowed(f)),
            None => Rgba::parse(name).filter(|_| name.starts_with('#')).map(|c| Cow::Owned(crate::region::derive(c, &self.recipes))),
        }
    }

    pub fn transition(&self, name: &str) -> Transition {
        self.motion.transitions.get(name).or_else(|| self.motion.transitions.get("default")).copied().unwrap_or(Transition { ms: 0.0, ease: Ease::Linear })
    }

    /// 枢纽卡的框此刻的样子：[frame] → 框皮肤 [frame.look.<名>]（加载时已合好）→ 实例覆盖里的背景（fill、tint）。
    /// 写错的皮肤名退回 [frame]。覆盖写了色板就在这里按它取好色；没写色板的 "@soft" 仍按所在分支的色板（画的时候）。
    /// 结果由调用方缓存（kb-scene looks.rs，同节点样式一起清）。
    pub fn frame_for(&self, own: Option<&NodePatch>) -> Frame {
        let mut f = own.and_then(|p| p.frame.as_deref()).and_then(|n| self.frame_looks.get(n)).unwrap_or(&self.frame).clone();
        let Some(p) = own else { return f };
        f.cover_mode.clone_from(&p.cover);
        if let Some(c) = &p.fill {
            f.fill = match &p.tint {
                Some(t) => ColorRef::Rgba(self.color(c, Some(t))),
                None => *c,
            };
        }
        f
    }

    /// 框里"墨"换成什么颜色（深色材质的粉笔白，SurfaceStyle.chalk）：只看实例覆盖选的框皮肤，不合整份框样子，
    /// 所以样式缓存（kb-scene looks.rs）每帧问也不费；没选皮肤、皮肤没写 chalk 是 None。
    pub fn chalk(&self, own: Option<&NodePatch>) -> Option<Rgba> {
        own?.frame.as_deref().and_then(|n| self.frame_looks.get(n))?.surface.chalk()
    }

    pub fn kind_name<'a>(&'a self, kind: &'a str) -> &'a str {
        self.kind.get(kind).and_then(|k| k.name.as_deref()).unwrap_or(kind)
    }
}

/// 皮肤、功能里按级别写的覆盖，取这一级的那份。
fn levels<'a>(lod: Lod, label: &'a Option<NodePatch>, card: &'a Option<NodePatch>) -> Option<&'a NodePatch> {
    match lod {
        Lod::Label => label.as_ref(),
        Lod::Card => card.as_ref(),
    }
}
