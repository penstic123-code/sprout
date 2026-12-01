//! 卡片皮肤（[skin.*]）、功能（[kind.*]）和零件名、细节级别。

use serde::Deserialize;
use crate::{NodePatch, Rgba};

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
