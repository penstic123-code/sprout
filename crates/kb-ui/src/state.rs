//! 跨帧要记住的东西：谁按着、谁有焦点、弹出的菜单、滚动位置、面板收起、过渡状态表。
//! 控件的"值"不在这里（开关开没开、选中哪一行都由调用方持有，见 event.rs）。

use std::{collections::HashMap, sync::Arc};

use kb_motion::Motion;
use kb_theme::NodeStyle;

use crate::{Id, widgets::chat_list::Laid};

#[derive(Default)]
pub struct UiState {
    pub(crate) active: Option<Id>,
    pub(crate) focus: Option<Id>,
    /// 此刻弹开着的菜单。
    pub(crate) open: Option<Id>,
    pub(crate) scroll: HashMap<Id, f32>,
    pub(crate) folded: HashMap<Id, bool>,
    /// 每个控件部件的样式过渡（悬停、按下、选中……）。
    pub(crate) styles: Motion<NodeStyle>,
    /// 旋钮位置、面板高度这类单个数的过渡。
    pub(crate) floats: Motion<f32>,
    /// 聊天消息排好的行，按（内容、宽度、主题版本）缓存；一帧没用到的丢掉（widgets/chat_list.rs）。
    pub(crate) laid: HashMap<u64, (Arc<Laid>, bool)>,
    /// 最近被点的那段链接文字的位置（物理像素）；预览面板贴在它旁边。
    pub(crate) link_at: kb_scene::draw::Rect,
}

impl UiState {
    /// 最近被点的链接文字的位置（Picked(列表.part("link"), 卡片序号) 发出的那一帧读）。
    pub fn link_at(&self) -> kb_scene::draw::Rect {
        self.link_at
    }

    /// 系统"减少动态效果"打开时传 true，所有时长按 0 处理。
    pub fn set_reduced(&mut self, reduced: bool) {
        self.styles.reduced = reduced;
        self.floats.reduced = reduced;
    }
}
