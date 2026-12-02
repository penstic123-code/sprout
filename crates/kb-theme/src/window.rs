//! [ui.window]：浮动小窗（design/map.md 第 7 节，kb-app float_window.rs）的尺寸、比例、留白、抓手和蒙层。
//! 最小化后贴底的小条是普通部件 [ui.window_bar]（登记在 kb-ui parts.rs）。

use serde::Deserialize;

use crate::Rgba;

#[derive(Clone, Copy, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct WindowRule {
    /// 普通小窗（区域、单张）的默认尺寸 [宽, 高]（逻辑像素）。
    pub default_size: [f32; 2],
    /// 单张卡片对照看的默认尺寸 [宽, 高]（逻辑像素）。
    pub card_size: [f32; 2],
    /// 「记一笔」小浮窗的默认尺寸 [宽, 高]（逻辑像素）。
    pub memo_size: [f32; 2],
    /// 拖拽改大小时的最小尺寸 [宽, 高]（逻辑像素）。
    pub min_size: [f32; 2],
    /// 阅读模式小窗的最小宽度（逻辑像素）。
    pub read_min_w: f32,
    /// 演示窗占可用区的默认宽高比例。
    pub demo: f32,
    /// 同时打开多个小窗时，每多一个的错开步长（逻辑像素）。
    pub cascade: f32,
    /// 窗口边距与标题栏留白（逻辑像素）。
    pub pad: f32,
    /// 标题栏按钮之间的间距（逻辑像素）。
    pub gap: f32,
    /// 标题栏左侧切换钮最多占窗宽的比例。
    pub title_max: f32,
    /// 右下角缩放抓手热区边长（逻辑像素）。
    pub grip: f32,
    /// 右下角两条斜线装饰：距边缩进、长斜线、短斜线、线宽（逻辑像素）。
    pub grip_inset: f32,
    pub grip_long: f32,
    pub grip_short: f32,
    pub grip_width: f32,
    /// 单张卡片内容滚轮步长（每格逻辑像素）。
    pub wheel: f32,
    /// 贴底最小化小条的单条最大宽度（逻辑像素）。
    pub tray_max_w: f32,
    /// 演示窗背景微暗蒙层颜色。
    pub veil: Rgba,
}
