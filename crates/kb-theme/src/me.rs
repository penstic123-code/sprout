//! [ui.me]：个人页的版面数（design/ui-redesign.md「个人页规矩」，样张 v3-me.js 的 ME）。
//! 卡、字、格子、柱的样子是普通部件（[ui.me_card]、[ui.me_cell_*]、[ui.me_bar_*]……）；这里只放摆放和格子 / 柱的规矩用的数。
//! 尺寸是逻辑像素（乘系统缩放成屏幕像素）。主题里的数读进来都是小数，周数、列数、门槛也写成 f32，用的地方取整。

use serde::Deserialize;

#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct MeRule {
    /// 版面宽 = 两列 col + 中间 gap（同收集盒），居中；窗口窄了就收窄。gap 也是两张卡之间的距离。
    pub col: f32,
    pub gap: f32,
    /// 版面离导航条下沿、离窗口底多远。
    pub top: f32,
    pub bottom: f32,
    /// 顶行（名字 + "设置"）的高，和它到记录卡的距离。
    pub head: f32,
    pub head_gap: f32,
    /// 卡内边距；记录卡里各块之间、AI 卡里各块之间的距离。
    pub pad: f32,
    pub rec_gap: f32,
    pub card_gap: f32,
    /// 数：几组大数字之间、数字和下面名字之间、数字和单位之间。
    pub nums_gap: f32,
    pub label_gap: f32,
    pub unit_gap: f32,
    /// 格子：近几周（一列一周、周一在上）；一天几张算第 1–4 档（0 张 = 内嵌色）；格子之间；月份行到格子。
    pub weeks: f32,
    pub levels: [f32; 4],
    pub cell_gap: f32,
    pub month_gap: f32,
    /// 各区域：分段条的高、段距；图例几列、行高、列距、页签 [宽, 高]、页签到名字。
    pub split_h: f32,
    pub split_gap: f32,
    pub legend_cols: f32,
    pub legend_row: f32,
    pub legend_gap: f32,
    pub tab: [f32; 2],
    pub tab_gap: f32,
    /// AI 柱：柱距、柱区最矮、没到的天画多高的一道、整理和对话之间的缝。
    pub bar_gap: f32,
    pub bar_min: f32,
    pub bar_stub: f32,
    pub bar_seam: f32,
    /// AI 卡里的一行（两种活）：行高、点的直径、点到名字。
    pub row: f32,
    pub dot: f32,
    pub row_gap: f32,
}
