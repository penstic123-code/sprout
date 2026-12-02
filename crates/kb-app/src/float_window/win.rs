//! 单个浮窗的状态：装什么内容（`Content`）、位置尺寸、拖动状态、上一帧的命中矩形。只存数据和"这个窗现在叫什么、画哪块白板"的判断，不画、不排版。

use std::sync::Arc;

use kb_ai::Target;
use kb_domain::{Id, Snapshot, demo};
use kb_motion::Motion;
use kb_scene::draw::Rect;
use kb_theme::Theme;
use kb_ui::id::Id as UiId;

use crate::{
    board_picker::{Choice, Mode},
    chat::target,
    page_doc::DocFetch,
    stage::Stage,
};

pub(super) fn win_id(wid: u64, part: &str) -> UiId {
    UiId::new("float_window").child(wid as usize).part(part)
}

/// 最小化后右边竖排小条的控件 id。
pub(super) fn bar_id(wid: u64) -> UiId {
    UiId::new("float_window_bar").child(wid as usize)
}

/// 单个浮窗装的内容。
pub(super) enum Content {
    /// AI 演示窗（淡紫点格底 + 微暗蒙层 + 选白板切换器 + 保留钮）。
    Demo { board: Option<Id> },
    /// 阅读页读书白板（靠右弹出、无蒙层、选白板切换器）。
    Read { book_title: String, board: Option<Id>, choice: Choice },
    /// 任意区域 / 收集盒单张白板（框实例）。
    Board { frame: Id },
    /// 这张卡所在的那块白板，镜头对准它、它带选中圈（复习时"在白板上看"：不离开当前页）。
    Locate { inst: Id },
    /// 单张卡片对照看（只读纸面排版 + 滚轮翻页）。
    Card { node: Id, inst: Option<Id>, fetch: DocFetch, scroll: f32, content_h: f32, photos: Vec<(usize, [f32; 2])> },
    /// 「记一笔」：一张新卡片的字（第一行是标题）。关窗时有字就落进收集盒，没字什么都不建。fresh：刚开，第一帧把光标放进去。
    Memo { text: String, fresh: bool },
}

/// 老库 Region 读书白板的过滤快照缓存（避免把整张根空间画进读书浮窗）。
pub(super) struct RegionSnap {
    pub region: Id,
    pub rev: u64,
    pub snap: Arc<Snapshot>,
}

pub(super) struct FloatWin {
    pub id: u64,
    pub content: Content,
    pub stage: Option<Stage>,
    pub opened_key: Option<Id>,
    pub region_snap: Option<RegionSnap>,
    /// 读书窗按书名找到的那块白板的框实例，按快照版本缓存（`by_title` 是整库哈希表，不能每帧建）。
    book_frame: std::cell::Cell<Option<(u64, Option<Id>)>>,
    /// 逻辑像素位置（None = 首次按默认规则摆位）。
    pub pos: Option<[f32; 2]>,
    /// 逻辑像素尺寸（None = 按默认尺寸）。
    pub size: Option<[f32; 2]>,
    pub minimized: bool,
    pub fullscreen: bool,
    /// 演示窗点了「保留」后的缩小飞出中。
    pub keeping: bool,
    /// 正在拖标题栏移动：(按下时指针物理坐标，按下时窗口逻辑左上角)。
    pub moving: Option<([f32; 2], [f32; 2])>,
    /// 正在拖右下角改大小：(按下时指针物理坐标，按下时窗口逻辑尺寸)。
    pub resizing: Option<([f32; 2], [f32; 2])>,
    /// 画布拖拽平移中的上一帧指针物理坐标。
    pub panning: Option<[f64; 2]>,
    /// 上一帧绘制后的物理矩形（用于点击置顶、滚轮与拖拽命中）。
    pub panel_rect: Rect,
    pub head_rect: Rect,
    pub canvas_rect: Rect,
    pub grip_rect: Rect,
    /// 窗口矩形与演示蒙层透明度动效（kb-motion）。
    pub rect_anim: Motion<[f32; 4]>,
    pub veil_anim: Motion<f32>,
    /// 首次打开后记录一次基线矩形，拖动/缩放期间直接贴手不滞后。
    pub seeded: bool,
    /// 错开序号（多浮窗同开时不完全重叠）。
    pub slot: usize,
    /// 摆在右边（盖层页里开的小窗：别压在页中间那张卡上）。
    pub beside: bool,
}

impl FloatWin {
    pub fn new(id: u64, content: Content, slot: usize) -> Self {
        Self {
            id,
            content,
            stage: None,
            opened_key: None,
            region_snap: None,
            book_frame: std::cell::Cell::new(None),
            pos: None,
            size: None,
            minimized: false,
            fullscreen: false,
            keeping: false,
            moving: None,
            resizing: None,
            panning: None,
            panel_rect: [0.0; 4],
            head_rect: [0.0; 4],
            canvas_rect: [0.0; 4],
            grip_rect: [0.0; 4],
            rect_anim: Motion::default(),
            veil_anim: Motion::default(),
            seeded: false,
            slot,
            beside: false,
        }
    }

    pub fn is_demo(&self) -> bool {
        matches!(self.content, Content::Demo { .. })
    }

    pub fn is_read(&self) -> bool {
        matches!(self.content, Content::Read { .. })
    }

    pub fn picker_mode(&self) -> Option<Mode> {
        match self.content {
            Content::Demo { .. } => Some(Mode::Demo),
            Content::Read { .. } => Some(Mode::Read),
            _ => None,
        }
    }

    pub fn clear_drags(&mut self) {
        self.moving = None;
        self.resizing = None;
        self.panning = None;
    }

    /// 标题栏显示的白板名：演示窗写它此刻开着的那块板的名字（没有板时写目标白板的名字），
    /// 读书白板写书名或所选白板，区域写它的标题，卡写卡标题。
    pub fn title(&self, theme: &Theme, snap: &Snapshot, target: Target) -> String {
        let shown = |t: &str| theme.shown_title(t).0.to_string();
        match &self.content {
            Content::Demo { board } => {
                let name = board.and_then(|b| kb_domain::board::space(snap, b)).map(|(_, name)| crate::board_picker::shown(&name).to_string());
                format!("★ {}", name.unwrap_or_else(|| target::label(target, snap).0))
            }
            Content::Read { book_title, choice, .. } => match choice {
                Choice::Book => book_title.clone(),
                Choice::Main => crate::board_picker::MAIN.into(),
                Choice::Board { name, .. } => name.clone(),
                Choice::NewDemo => "演示".into(),
            },
            Content::Board { frame: inst } | Content::Locate { inst } => shown(snap.instance(*inst).and_then(|i| snap.nodes.get(&i.node)).map_or("", |n| &n.title)),
            Content::Card { node, .. } => shown(snap.nodes.get(node).map_or("", |n| &n.title)),
            Content::Memo { .. } => crate::page::MEMO.into(),
        }
    }

    /// 演示窗里当前关联的演示板枢纽卡 id（有内容时才出「保留」钮）。
    pub fn demo_node(&self, snap: &Snapshot) -> Option<Id> {
        let Content::Demo { board: Some(b) } = self.content else { return None };
        if snap.nodes.get(&b).is_some_and(demo::is_demo) && demo::frame(snap, b).is_some() {
            return Some(b);
        }
        snap.instance(b).map(|i| i.node).filter(|n| snap.nodes.get(n).is_some_and(demo::is_demo))
    }

    /// 解析画布要展示的目标：(框实例 id, 老库 Region id)。
    pub fn board_target(&self, snap: &Snapshot) -> (Option<Id>, Option<Id>) {
        let shown_frame = |b: Id| demo::frame(snap, b).or_else(|| snap.instance(b).map(|i| i.id));
        match &self.content {
            Content::Demo { board } => (board.and_then(shown_frame), None),
            Content::Read { book_title, board, .. } => {
                let fid = board.and_then(shown_frame).or_else(|| match self.book_frame.get() {
                    Some((rev, fid)) if rev == snap.rev => fid,
                    _ => {
                        let fid = book_frame_by_title(snap, book_title);
                        self.book_frame.set(Some((snap.rev, fid)));
                        fid
                    }
                });
                let rid = if fid.is_none() {
                    board.filter(|id| snap.regions.contains_key(id)).or_else(|| snap.region_named(book_title).map(|r| r.id))
                } else {
                    None
                };
                (fid, rid)
            }
            Content::Board { frame } => (snap.instance(*frame).map(|i| i.id), None),
            Content::Locate { .. } | Content::Card { .. } | Content::Memo { .. } => (None, None),
        }
    }
}

/// 书架上标题等于书名的那块读书白板的框实例（没指定白板时的兜底）。
fn book_frame_by_title(snap: &Snapshot, title: &str) -> Option<Id> {
    let same_title = snap.by_title().remove(title)?;
    snap.instances
        .iter()
        .find(|i| kb_domain::shelf::holds(i) && i.parent.is_none() && same_title.contains(&i.node) && snap.nodes.get(&i.node).is_some_and(|n| n.kind == kb_domain::board::KIND))
        .map(|i| i.id)
}
