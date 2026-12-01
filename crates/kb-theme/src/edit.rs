//! [edit]：白板编辑手势的数（ui-redesign.md「白板编辑规矩」；样张 v3-edit.js 的 ED）。
//! 屏上大小（手柄、抓取范围、阈值、对齐吸附、小签）是逻辑像素，用时乘 dpr；网格、最小尺寸是世界单位（卡的尺寸单位）。
//! 选中框本身是节点样式（[state.selected] glow），因为它跟着状态过渡、跟着卡的圆角和角形。

use serde::Deserialize;

use crate::Rgba;

#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct EditRule {
    /// 按下后移动超过这么远才算拖动（逻辑像素），免得手抖把单击变成拖动。
    pub slop: f64,
    /// 移动、改大小吸的网格（世界单位）。
    pub grid: f64,
    /// 只拖一张卡时，离别的卡的边 / 中线这么近（逻辑像素）就先吸过去、画对齐线。
    pub snap: f64,
    /// 手柄：角是 corner 见方的小方块，边是 side = [长, 宽] 的短条（现在只出四角）；
    /// 抓取范围是 grab 见方（手柄的两倍）。白底 fill、墨圈 ring（ring_width 宽）。
    pub corner: f32,
    pub side: [f32; 2],
    pub grab: f32,
    pub fill: Rgba,
    pub ring: Rgba,
    pub ring_width: f32,
    /// 最小尺寸（世界单位）：卡 [宽, 高]，照片只管宽（高跟着比例）。
    pub min_card: [f64; 2],
    pub min_photo: f64,
    /// 框选框：一根细线 + 很淡的底。
    pub marquee: Line,
    pub marquee_fill: Rgba,
    /// 对齐细线。
    pub guide: Line,
    /// 改大小时指针旁的"宽 × 高"小签。
    pub pill: Pill,
    /// 锁住的卡右上角里的小锁（平时就看得见，不用选中）。
    pub lock: Badge,
}

/// 角上的小图标：size 见方、笔画 width 宽（逻辑像素），离卡的右、上边 inset。
#[derive(Clone, Copy, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Badge {
    pub size: f32,
    pub width: f32,
    pub inset: f32,
    pub color: Rgba,
}

#[derive(Clone, Copy, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Line {
    pub color: Rgba,
    pub width: f32,
}

#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Pill {
    /// 墨色底、浅色字。
    pub fill: Rgba,
    pub ink: Rgba,
    pub size: f32,
    pub weight: f32,
    pub font: String,
    /// 字到边 [横, 竖]、圆角、离指针 [右, 下]（逻辑像素）。
    pub pad: [f32; 2],
    pub radius: f32,
    pub at: [f32; 2],
}
