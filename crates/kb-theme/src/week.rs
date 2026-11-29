//! [week]：周历（连带月、日视图和时间线）的数（ui-redesign.md「日程规矩」周历、拖事件；样张 v3-plan.js 的 PL）。
//! 时间的数（时段、吸附、默认时长）是分钟或小时；版面的数（左栏、间距、把手、矮块）是视图里的世界单位（跟着 k 缩放）。
//! 事件块的样子是 [component.view_event]，格子和日期行的样子是 [component.view_calendar]。

use serde::Deserialize;

#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct WeekRule {
    /// 看得见的时段：[起, 止]，整点小时。
    pub hours: [f32; 2],
    /// 拖动、拉长都吸到这么多分钟，也是事件最短的长度。
    pub snap: f32,
    /// 没写 `end` 的事件、从待安排拖进格子的卡，默认这么多分钟。
    pub len: f32,
    /// 左边写整点钟点的一栏宽。
    pub gutter: f32,
    /// 事件块四周各让开的空（相邻事件之间是两倍）。
    pub gap: f32,
    /// 事件块底边的拉长把手高。
    pub grip: f32,
    /// 事件块矮于这么多（世界单位）放不下标题加时间两行，并成一行。
    pub short: f32,
    /// 今天那一列垫底的圆角。
    pub col_radius: f32,
    /// 在日历、时间线画面空处横着拖这么远（逻辑像素）松手，翻一个日期窗口。
    pub turn: f32,
    /// 月视图日子格里一行事件、时间线一条的高。
    pub line: f32,
}
