//! 跨帧要记住的东西：谁按着、谁有焦点、弹出的菜单、滚动位置、面板收起、过渡状态表、命中表、合好的部件样式。
//! 一个窗口一份（一帧一个 Ui，各层共用）。
//! 控件的"值"不在这里（开关开没开、选中哪一行都由调用方持有，见 event.rs）。

use std::{collections::HashMap, sync::Arc};

use kb_motion::Motion;
use kb_scene::draw::Point;
use kb_theme::NodeStyle;

use crate::{Id, Layer, hits::Hits, widgets::{chat_list::Laid, tag::Hover}};

#[derive(Default)]
pub struct UiState {
    /// 量字宽（按钮里图标 + 字整体居中要知道字多宽）：和画字共用 kb-text 的排版和字体，自带缓存。
    pub(crate) text: kb_text::Measurer,
    pub(crate) active: Option<Id>,
    pub(crate) focus: Option<Id>,
    /// 此刻弹开着的菜单。
    pub(crate) open: Option<Id>,
    /// 这一帧的 Esc 已被某个部件用掉（`Ui::take_escape`）；一帧一个 Ui，Ui::new 清零。
    pub(crate) esc_taken: bool,
    pub(crate) scroll: HashMap<Id, f32>,
    /// 每个控件部件的样式过渡（悬停、按下、选中……）。
    pub(crate) styles: Motion<NodeStyle>,
    /// 侧栏宽度、标签页下划线这类单个数的过渡。
    pub(crate) floats: Motion<f32>,
    /// 弹层的开合进度和关掉后的残影（pop.rs）。
    pub(crate) pop_motion: Motion<f32>,
    pub(crate) pops: HashMap<Id, crate::pop::Pop>,
    /// 画过一帧了（第一帧的弹层不做打开动画）。
    pub(crate) framed: bool,
    /// 聊天消息排好的行，按（内容、宽度、主题版本）缓存；一帧没用到的丢掉（widgets/chat_list.rs）。
    pub(crate) laid: HashMap<u64, (Arc<Laid>, bool)>,
    /// 最近被点的那段链接文字的位置（物理像素）；预览面板贴在它旁边。
    pub(crate) link_at: kb_scene::draw::Rect,
    /// 各层登记的矩形（hits.rs）。
    pub(crate) hits: Hits,
    /// 部件在某组状态下合好的样式，按（部件, 状态位）记；主题换了版本就清空（`looks_of` 是记的时候的版本）。
    pub(crate) looks: HashMap<(Id, u8), NodeStyle>,
    pub(crate) looks_of: u64,
    /// 悬停名字签正在计时的那颗钮（widgets/tag.rs）。
    pub(crate) tag: Option<Hover>,
    /// 这一帧有没有人摆过悬停签：一帧都没摆（那排钮退下了），计时就作废，回来时从头等。
    pub(crate) tag_seen: bool,
    /// 页滚动条每条的记忆（widgets/rail.rs）。
    pub(crate) rail: HashMap<Id, Rail>,
    /// 抓手上一次被点（没拖开）的时刻：两下够近就是双击（widgets/grip.rs）。
    pub(crate) grip_click: Option<f64>,
    /// 抓手按下时指针的横坐标（物理像素）：松手时比一比，挪远了就是拖，不是点按（widgets/grip.rs）。
    pub(crate) grip_press: Option<f32>,
}

/// 一条页滚动条：上次见到的滚动量和它变的时刻（滚过不久才清楚）、按下时抓住滑块的哪一点（-1 = 没在拖）。
#[derive(Clone, Copy)]
pub(crate) struct Rail {
    pub last: f32,
    pub at: f64,
    pub grab: f32,
}

impl UiState {
    /// 最近被点的链接文字的位置（Picked(列表.part("link"), 卡片序号) 发出的那一帧读）。
    pub fn link_at(&self) -> kb_scene::draw::Rect {
        self.link_at
    }

    /// p 归哪一层（上一帧的命中表）：调用方按它决定指针给不给自己的东西（kb-app：只有 `Layer::BASE` 的地方归白板）。
    pub fn top(&self, p: Point) -> Layer {
        self.hits.top(p)
    }

    /// 系统"减少动态效果"打开时传 true，所有时长按 0 处理。
    pub fn set_reduced(&mut self, reduced: bool) {
        self.styles.reduced = reduced;
        self.floats.reduced = reduced;
        self.pop_motion.reduced = reduced;
    }
}
