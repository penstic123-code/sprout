//! [ui.*]：控件样式表，和按名取出的 `Look`。

use std::collections::HashMap;
use serde::Deserialize;
use crate::{NodePatch, NodeStyle};
use super::*;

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
    /// 最后用的标题装饰名（[heading.<名>]；没写或写错是 None）：浮条"标题"钮标出当前那一枚。
    pub heading: Option<&'a str>,
}
