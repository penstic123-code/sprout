//! [recall.*]：闪卡复习页的版面和动作的数（design/ui-redesign.md「闪卡规矩」复习那几行，样张 v3-cards.js 的 FC）。
//! 卡、钮、字的样子是普通部件（[ui.study_*]）；这里只放摆放、手势门槛、动作距离这些规矩用的数。
//! 尺寸是逻辑像素（乘系统缩放成屏幕像素），角度是度；时长不在这里，在 [motion] 的 flip / tear / fly / rise / pile。

use serde::Deserialize;

use crate::color::Rgba;

fn default_board_edge() -> [f32; 2] {
    [5.0, 6.0]
}

#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct RecallRule {
    pub study: StudyRule,
    pub home: HomeRule,
    pub seal: SealRule,
    /// 卡包右键菜单里的可选色板名单（`id` 对应 `[palette]` 色板名）。
    pub deck_colors: Vec<DeckColor>,
    /// 白板上做成闪卡的卡底下多露一张卡边：[往下露多少, 两边各缩多少]（逻辑像素，ui-redesign.md「闪卡」）。
    #[serde(default = "default_board_edge")]
    pub board_edge: [f32; 2],
}

/// 闪卡首页和卡包页自己的摆放数（逻辑像素，时长在 [motion]）：右栏预览的小条、切换动效、鼠标离开的防抖。
#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct HomeRule {
    /// 右栏顶上时间筛选条：片高、片间距、离头行多远。
    pub chip_h: f32,
    pub chip_gap: f32,
    pub chip_top: f32,
    /// 右栏卡往下让出多少（给筛选条）。
    pub chip_room: f32,
    /// 右栏头行里“未分类”小钮：宽、高、向右伸出多少。
    pub back: [f32; 3],
    /// 切卡包时新卡从右侧滑进的距离；旧卡、新卡裁剪框往四周放出多少（影子不被裁）：[横, 竖]。
    pub slide: f32,
    pub clip: [f32; 2],
    /// 鼠标离开左侧文件夹后退回“未分类”前的防抖（秒），免得斜着移向右栏时闪。
    pub leave_grace: f32,
    /// 卡包菜单里颜色点：直径、点距、选中点里的小白点占直径的比例。
    pub swatch: [f32; 3],
}

/// 卡包可选颜色的一格（主题可自定义名单与顺序）。
#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct DeckColor {
    pub id: String,
    pub name: String,
}

#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct StudyRule {
    /// 卡宽；卡高按窗口取、夹在 [最矮, 最高]；卡离顶（返回钮那一行下面）多远、卡底到评分钮多远、评分钮到窗口底至少多远。
    pub card_w: f32,
    pub card_h: [f32; 2],
    pub top: f32,
    pub grade_gap: f32,
    pub bottom: f32,
    /// 问题区占卡高：一般、选择题（选项要地方）、带图（左图右字）；图占问题区宽多少。
    pub ask: f32,
    pub ask_choice: f32,
    pub ask_img: f32,
    pub img_w: f32,
    /// 左图的圆角：占卡圆角的几成。
    pub img_radius: f32,
    /// 问题不超过这么多字用大字（部件 title），否则用 body。
    pub short: f32,
    /// 后面露出的两张卡底：每张往下露多少、每张两边各缩多少。
    pub peek: [f32; 2],
    /// 卡两边 ‹ › 离卡多远。
    pub side: f32,
    /// 右上进度字（“3 / 6”）占的那一行高。
    pub dot: f32,
    /// 右下已做堆：[宽, 高]、离窗口右下多远、落进去时缩到多小。
    pub pile: [f32; 2],
    pub pile_gap: f32,
    pub pile_scale: f32,
    /// 拖卡评分：横、往上过多远松手才算；每像素转多少度、最多转多少度。
    pub drag: [f32; 2],
    pub tilt: f32,
    pub tilt_max: f32,
    /// 飞走先朝评分方向飞多远；判完（选择、填空）停多久才飞（秒）。
    pub fly: f32,
    pub judged: f32,
    /// 左上路径最多写几格；卡包套得更深就把中间收成一格"…"，免得伸到进度点底下。
    pub crumbs: f32,
    /// 翻面前右下的小折角。
    pub fold: f32,
    /// 选项一行高、行距；作答框高；填空框按答案字数算宽：每字多少 em，另加多少 em。
    pub option_h: f32,
    pub option_gap: f32,
    pub field_h: f32,
    pub blank_em: [f32; 2],
    /// 结束页：一堆 [宽, 高]、堆距、每张卡在堆里露多厚、一堆最多画几层、堆到下面字的距离、各行之间。
    pub end_pile: [f32; 2],
    pub end_gap: f32,
    pub end_layer: f32,
    pub end_layers: f32,
    pub end_row: f32,
}

/// 撕纸那种揭开的封纸：全屏唯一带纸纹的面、比卡面暗一点（restyle-v3.md 1.6，不进通用令牌）。
#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SealRule {
    pub color: Rgba,
    /// 纸纹（Tile::Paper）的浓度和放大倍数。
    pub grain: f32,
    pub grain_scale: f32,
    /// 上沿的齿孔：孔距、孔径、离上沿多远。
    pub hole_gap: f32,
    pub hole: f32,
    pub hole_top: f32,
    /// 撕开后落下多远、转多少度。
    pub fall: f32,
    pub turn: f32,
}
