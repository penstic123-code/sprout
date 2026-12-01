//! 通用浮动小窗（design/map.md 第 7 节）：对照看卡片/区域、收集盒单张白板、阅读页读书白板、AI 演示窗共用这一个部件。
//! - 支持同时开多个小窗，点击任一小窗自动置顶，Esc 先收起选白板弹层、再关最顶层未最小化的小窗；
//! - 统一窗口交互：标题栏拖动移动、右下角拖拽改大小、最小化为贴底小条（点击恢复）、全屏 / 小窗切换、关闭；
//! - 仅演示窗开背景微暗蒙层，画布底沿用 `[frame.look.ai_demo]` 淡紫点格，标题栏带「保留」钮（走 `demo_steps::keep` + `kb_layout::room` 找空位）并缩小飞出；
//! - 区域 / 单张 / 演示板 / 读书白板用独立 `Stage`（`here = Some(frame)` 只画该板内容；老库 Region 读书白板按区域过滤快照，不画整张根空间）；
//! - 单张卡片对照看复用 `kb_scene::page::paint`（`Mode::Focus`，后台 `DocFetch` 取文档，滚轮翻页）。
//! - 尺寸、留白、抓手与蒙层全部来自主题 `[ui.window]` 与 `[ui.window_bar]`，动效走 `kb-motion`。

use std::{path::Path, sync::Arc};

use kb_ai::Target;
use kb_domain::{Id, Snapshot, demo};
use kb_motion::Motion;
use kb_scene::{
    Board, Viewport,
    draw::{Prim, Rect},
    measure,
    page::{self, Mode as PageMode, Sheet},
    sheet,
    skins::Sounds,
    space::Config as SpaceConfig,
    surface::{self, Ruler},
    ui::Ui as BoardUi,
};
use kb_theme::Theme;
use kb_ui::{Cursor, Event, Flags, Icon, Input, Ui, geom::contains, id::Id as UiId};

use crate::{
    board_picker::{BoardPicker, Choice, Mode},
    chat::target,
    layers::COVER,
    measure::Measure,
    page_doc::DocFetch,
    page_text::PageText,
    page_view::Origin,
    stage::Stage,
};

fn win_id(wid: u64, part: &str) -> UiId {
    UiId::new("float_window").child(wid as usize).part(part)
}

fn bar_id(wid: u64) -> UiId {
    UiId::new("float_window_bar").child(wid as usize)
}

/// 小窗里这一帧需要主界面执行的动作。
pub enum Action {
    /// 用户在演示窗 / 读书白板小窗左上角切换器里选了新白板。
    Switch { mode: Mode, choice: Choice },
    /// 用户在演示窗标题栏点了「保留」：交给命令线程落进主地图空位（`demo_steps::keep`）。
    KeepDemo(Id),
}

pub struct In<'a> {
    pub theme: &'a Theme,
    pub snap: &'a Arc<Snapshot>,
    pub area: Rect,
    pub win: [f32; 2],
    pub input: &'a Input,
    pub root: Option<&'a Path>,
    pub dpr: f32,
    pub now: f64,
    pub reduced: bool,
    pub target: Target,
    pub space_cfg: SpaceConfig,
    pub sounds: Sounds<'a>,
}

/// 单个小窗装的内容。
enum Content {
    /// AI 演示窗（淡紫点格底 + 微暗蒙层 + 选白板切换器 + 保留钮）。
    Demo { board: Option<Id> },
    /// 阅读页读书白板（靠右弹出、无蒙层、选白板切换器）。
    Read { book_title: String, board: Option<Id>, choice: Choice },
    /// 任意区域 / 收集盒单张白板。
    Board { frame: Id, title: String },
    /// 单张卡片对照看（只读纸面排版 + 滚轮翻页）。
    Card { node: Id, inst: Option<Id>, fetch: DocFetch, scroll: f32, content_h: f32, photos: Vec<(usize, [f32; 2])> },
}

/// 老库 Region 读书白板的过滤快照缓存（避免把整张根空间画进读书小窗）。
struct RegionSnap {
    region: Id,
    rev: u64,
    snap: Arc<Snapshot>,
}

struct FloatWin {
    id: u64,
    content: Content,
    stage: Option<Stage>,
    opened_key: Option<Id>,
    region_snap: Option<RegionSnap>,
    /// 逻辑像素位置（None = 首次按默认规则摆位）。
    pos: Option<[f32; 2]>,
    /// 逻辑像素尺寸（None = 按默认尺寸）。
    size: Option<[f32; 2]>,
    minimized: bool,
    fullscreen: bool,
    /// 演示窗点了「保留」后的缩小飞出中。
    keeping: bool,
    /// 正在拖标题栏移动：(按下时指针物理坐标，按下时窗口逻辑左上角)。
    moving: Option<([f32; 2], [f32; 2])>,
    /// 正在拖右下角改大小：(按下时指针物理坐标，按下时窗口逻辑尺寸)。
    resizing: Option<([f32; 2], [f32; 2])>,
    /// 画布拖拽平移中的上一帧指针物理坐标。
    panning: Option<[f64; 2]>,
    /// 上一帧绘制后的物理矩形（用于点击置顶、滚轮与拖拽命中）。
    panel_rect: Rect,
    head_rect: Rect,
    canvas_rect: Rect,
    grip_rect: Rect,
    /// 窗口矩形与演示蒙层透明度动效（kb-motion）。
    rect_anim: Motion<[f32; 4]>,
    veil_anim: Motion<f32>,
    /// 首次打开后记录一次基线矩形，拖动/缩放期间直接贴手不滞后。
    seeded: bool,
    /// 错开序号（多小窗同开时不完全重叠）。
    slot: usize,
}

impl FloatWin {
    fn new(id: u64, content: Content, slot: usize) -> Self {
        Self {
            id,
            content,
            stage: None,
            opened_key: None,
            region_snap: None,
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
        }
    }

    fn is_demo(&self) -> bool {
        matches!(self.content, Content::Demo { .. })
    }

    fn is_read(&self) -> bool {
        matches!(self.content, Content::Read { .. })
    }

    fn picker_mode(&self) -> Option<Mode> {
        match self.content {
            Content::Demo { .. } => Some(Mode::Demo),
            Content::Read { .. } => Some(Mode::Read),
            _ => None,
        }
    }

    fn clear_drags(&mut self) {
        self.moving = None;
        self.resizing = None;
        self.panning = None;
    }

    /// 最小化条与标题栏显示的简短标题。
    fn title(&self, snap: &Snapshot, target: Target) -> String {
        match &self.content {
            Content::Demo { .. } => {
                let (label, _) = target::label(target, snap);
                format!("★ {label}")
            }
            Content::Read { book_title, choice, .. } => match choice {
                Choice::Book => book_title.clone(),
                Choice::Main => "主地图".into(),
                Choice::Board { name, .. } => name.clone(),
                Choice::NewDemo => "演示".into(),
            },
            Content::Board { frame, title } => snap
                .instance(*frame)
                .and_then(|i| snap.nodes.get(&i.node))
                .map(|n| n.title.clone())
                .filter(|t| !t.is_empty())
                .unwrap_or_else(|| title.clone()),
            Content::Card { node, .. } => snap
                .nodes
                .get(node)
                .map(|n| n.title.clone())
                .filter(|t| !t.is_empty())
                .unwrap_or_else(|| "无标题".into()),
        }
    }

    /// 演示窗里当前关联的演示板枢纽卡 id（有内容时才出「保留」钮）。
    fn demo_node(&self, snap: &Snapshot) -> Option<Id> {
        let Content::Demo { board: Some(b) } = self.content else { return None };
        if snap.nodes.get(&b).is_some_and(demo::is_demo) && demo::frame(snap, b).is_some() {
            return Some(b);
        }
        snap.instance(b).map(|i| i.node).filter(|n| snap.nodes.get(n).is_some_and(demo::is_demo))
    }

    /// 解析画布要展示的目标：(框实例 id, 老库 Region id)。
    fn board_target(&self, snap: &Snapshot) -> (Option<Id>, Option<Id>) {
        match &self.content {
            Content::Demo { board } => {
                let fid = board.and_then(|b| demo::frame(snap, b).or_else(|| snap.instance(b).map(|i| i.id)));
                (fid, None)
            }
            Content::Read { book_title, board, .. } => {
                let fid = board
                    .and_then(|b| demo::frame(snap, b).or_else(|| snap.instance(b).map(|i| i.id)))
                    .or_else(|| {
                        snap.instances
                            .iter()
                            .find(|i| {
                                kb_domain::shelf::holds(i)
                                    && i.parent.is_none()
                                    && snap.nodes.get(&i.node).is_some_and(|n| n.kind == kb_domain::board::KIND && n.title == *book_title)
                            })
                            .map(|i| i.id)
                    });
                let rid = if fid.is_none() {
                    board
                        .filter(|id| snap.regions.contains_key(id))
                        .or_else(|| snap.region_named(book_title).map(|r| r.id))
                } else {
                    None
                };
                (fid, rid)
            }
            Content::Board { frame, .. } => {
                let fid = snap.instance(*frame).map(|i| i.id);
                (fid, None)
            }
            Content::Card { .. } => (None, None),
        }
    }
}

/// 浮动小窗管理器：统一维护全部已开小窗的堆叠顺序、最小化条、选白板弹层与卡片排版器。
pub struct FloatWindows {
    windows: Vec<FloatWin>,
    next_id: u64,
    picker: BoardPicker,
    picker_owner: Option<u64>,
    page_text: PageText,
    measure: Measure,
    card_prims: Vec<Prim>,
}

impl Default for FloatWindows {
    fn default() -> Self {
        Self {
            windows: Vec::new(),
            next_id: 1,
            picker: BoardPicker::new("popup_board_picker"),
            picker_owner: None,
            page_text: PageText::default(),
            measure: Measure::default(),
            card_prims: Vec::new(),
        }
    }
}

impl FloatWindows {
    /// 是否有任意小窗存在（含最小化）。
    #[cfg(test)]
    pub fn is_open(&self) -> bool {
        !self.windows.is_empty()
    }

    /// 是否有未最小化的小窗正在显示。
    pub fn has_visible(&self) -> bool {
        self.windows.iter().any(|w| !w.minimized)
    }

    /// 是否有未最小化的阅读读书白板小窗正在显示。
    pub fn has_read_open(&self) -> bool {
        self.windows.iter().any(|w| w.is_read() && !w.minimized)
    }

    pub fn picker_open(&self) -> bool {
        self.picker.is_open()
    }

    /// 收起选白板弹层（弹层栈用），收了返回 true。
    pub fn close_picker(&mut self) -> bool {
        let was = self.picker.is_open();
        self.picker.close();
        self.picker_owner = None;
        was
    }

    fn alloc_id(&mut self) -> u64 {
        let id = self.next_id;
        self.next_id += 1;
        id
    }

    fn bring_to_front(&mut self, idx: usize) {
        if idx + 1 < self.windows.len() {
            let w = self.windows.remove(idx);
            self.windows.push(w);
        }
    }

    /// 指针按下时置顶命中的最顶层小窗；若未命中任一小窗且有演示窗开着，则关闭演示窗（点蒙层关闭）。返回是否命中了小窗。
    fn press_at(&mut self, p: [f32; 2]) -> bool {
        if let Some(idx) = self.windows.iter().rposition(|w| !w.minimized && !w.keeping && contains(w.panel_rect, p)) {
            self.bring_to_front(idx);
            return true;
        }
        if let Some(idx) = self.windows.iter().rposition(|w| !w.minimized && !w.keeping && w.is_demo()) {
            let wid = self.windows[idx].id;
            self.close_id(wid);
        }
        false
    }

    /// 打开或切到 AI 演示窗。
    pub fn open_demo(&mut self, board: Option<Id>) {
        self.picker.close();
        self.picker_owner = None;
        if let Some(idx) = self.windows.iter().position(|w| w.is_demo()) {
            let w = &mut self.windows[idx];
            if let Content::Demo { board: cur } = &mut w.content
                && *cur != board
            {
                *cur = board;
                w.opened_key = None;
            }
            w.minimized = false;
            w.keeping = false;
            w.clear_drags();
            self.bring_to_front(idx);
            return;
        }
        let id = self.alloc_id();
        let slot = self.windows.len();
        self.windows.push(FloatWin::new(id, Content::Demo { board }, slot));
    }

    /// 打开或更新阅读页读书白板小窗。
    pub fn open_book_board(&mut self, book_title: String, region: Option<Id>) {
        self.picker.close();
        self.picker_owner = None;
        if let Some(idx) = self.windows.iter().position(|w| w.is_read()) {
            let w = &mut self.windows[idx];
            if let Content::Read { book_title: bt, board, choice } = &mut w.content {
                *bt = book_title;
                *choice = Choice::Book;
                if *board != region {
                    *board = region;
                    w.opened_key = None;
                }
            }
            w.minimized = false;
            w.clear_drags();
            self.bring_to_front(idx);
            return;
        }
        let id = self.alloc_id();
        let slot = self.windows.len();
        self.windows.push(FloatWin::new(id, Content::Read { book_title, board: region, choice: Choice::Book }, slot));
    }

    /// 在小窗中打开任意区域或收集盒单张白板（已开同一块则恢复并置顶）。
    pub fn open_board(&mut self, frame: Id, title: String) {
        if let Some(idx) = self.windows.iter().position(|w| matches!(w.content, Content::Board { frame: f, .. } if f == frame)) {
            let w = &mut self.windows[idx];
            w.minimized = false;
            w.clear_drags();
            self.bring_to_front(idx);
            return;
        }
        let id = self.alloc_id();
        let slot = self.windows.len();
        self.windows.push(FloatWin::new(id, Content::Board { frame, title }, slot));
    }

    /// 在小窗中打开单张卡片对照看（已开同一张则恢复并置顶）。
    pub fn open_card(&mut self, node: Id, inst: Option<Id>) {
        if let Some(idx) = self.windows.iter().position(|w| matches!(w.content, Content::Card { node: n, .. } if n == node)) {
            let w = &mut self.windows[idx];
            w.minimized = false;
            w.clear_drags();
            self.bring_to_front(idx);
            return;
        }
        let id = self.alloc_id();
        let slot = self.windows.len();
        self.windows.push(FloatWin::new(
            id,
            Content::Card { node, inst, fetch: DocFetch::default(), scroll: 0.0, content_h: 0.0, photos: Vec::new() },
            slot,
        ));
    }

    /// 关闭 AI 演示窗（切回主地图或主地图上的区域时）。
    pub fn close_demo(&mut self) {
        self.close_where(|w| w.is_demo());
    }

    /// 关闭阅读读书白板小窗（切回主地图或再次点击读书白板钮时）。
    pub fn close_read(&mut self) {
        self.close_where(|w| w.is_read());
    }

    fn close_where(&mut self, pred: impl Fn(&FloatWin) -> bool) {
        if let Some(owner) = self.picker_owner
            && self.windows.iter().any(|w| w.id == owner && pred(w))
        {
            self.picker.close();
            self.picker_owner = None;
        }
        self.windows.retain(|w| !pred(w));
    }

    fn close_id(&mut self, wid: u64) {
        if self.picker_owner == Some(wid) {
            self.picker.close();
            self.picker_owner = None;
        }
        self.windows.retain(|w| w.id != wid);
    }

    /// Esc：先收起选白板弹层，再关闭最顶层未最小化的小窗。
    pub fn esc(&mut self) -> bool {
        if self.close_picker() {
            return true;
        }
        if let Some(idx) = self.windows.iter().rposition(|w| !w.minimized) {
            let wid = self.windows[idx].id;
            self.close_id(wid);
            return true;
        }
        false
    }

    /// 指针此刻是否落在任一可见小窗或演示蒙层上（决定滚轮归小窗还是主地图）。
    pub fn wants_wheel(&self, pointer: [f64; 2]) -> bool {
        if self.picker.is_open() {
            return true;
        }
        let pf = [pointer[0] as f32, pointer[1] as f32];
        self.windows.iter().any(|w| !w.minimized && (w.is_demo() || contains(w.panel_rect, pf)))
    }

    /// 滚轮：命中顶层可见小窗画布时缩放白板或滚动卡片正文；命中小窗外壳或演示蒙层时消费掉不穿到主地图。
    pub fn wheel(&mut self, pointer: [f64; 2], delta_y: f64, theme: &Theme) -> bool {
        if self.picker.is_open() {
            return true;
        }
        let pf = [pointer[0] as f32, pointer[1] as f32];
        let hit = self.windows.iter_mut().rev().find(|w| !w.minimized && contains(w.panel_rect, pf));
        let Some(w) = hit else {
            return self.windows.iter().any(|w| !w.minimized && w.is_demo());
        };
        if !contains(w.canvas_rect, pf) {
            return true;
        }
        match &mut w.content {
            Content::Card { scroll, content_h, .. } => {
                let view_h = (w.canvas_rect[3] - w.canvas_rect[1]).max(1.0);
                let max_s = (*content_h - view_h).max(0.0);
                let dpr = w.stage.as_ref().map_or(1.0, |s| s.view.dpr as f32);
                *scroll = (*scroll - delta_y as f32 * theme.ui.window.wheel * dpr).clamp(0.0, max_s);
            }
            _ => {
                if let Some(stage) = w.stage.as_mut() {
                    let local = [pointer[0] - w.canvas_rect[0] as f64, pointer[1] - w.canvas_rect[1] as f64];
                    let k = (delta_y * theme.view.wheel).exp();
                    let next = (stage.view.zoom * k).clamp(theme.view.zoom_min, theme.view.zoom_max);
                    let at = stage.view.to_world(local);
                    stage.view.zoom = next;
                    let after = stage.view.to_world(local);
                    stage.view.pan[0] += at[0] - after[0];
                    stage.view.pan[1] += at[1] - after[1];
                }
            }
        }
        true
    }

    /// 绘制全部小窗与贴底最小化条，返回是否仍在动画或后台加载中。
    pub fn frame(&mut self, ui: &mut Ui, f: &In) -> bool {
        if self.windows.is_empty() {
            return false;
        }
        let d = f.dpr;
        let rule = &f.theme.ui.window;
        let pad = rule.pad * d;
        let gap = rule.gap * d;
        let full: Rect = [0.0, 0.0, f.win[0], f.win[1]];
        let min_w = rule.min_size[0] * d;
        let min_h = rule.min_size[1] * d;
        let max_w = ((f.area[2] - f.area[0]) - pad * 2.0).max(min_w);
        let max_h = ((f.area[3] - f.area[1]) - pad * 2.0).max(min_h);
        let head_h = ui.size("button")[1] + pad;
        let grip = rule.grip * d;

        // 1) 点击置顶：按下时命中最顶层的未最小化小窗就提至最前；点在演示窗蒙层空白处关闭该演示窗。
        if f.input.pressed
            && !self.picker.is_open()
            && let Some(p) = f.input.pointer
        {
            let _ = self.press_at(p);
            if self.windows.is_empty() {
                return false;
            }
        }

        // 决定哪个窗口响应本帧指针拖拽（仅最顶层命中的那个，或已经在拖/改大小/平移的那个）。
        let active_wid = self
            .windows
            .iter()
            .rev()
            .find(|w| !w.minimized && !w.keeping && (w.moving.is_some() || w.resizing.is_some() || w.panning.is_some()))
            .or_else(|| {
                f.input.pointer.and_then(|p| {
                    self.windows.iter().rev().find(|w| !w.minimized && !w.keeping && contains(w.panel_rect, p))
                })
            })
            .map(|w| w.id);

        let mut animating = false;
        let mut finished_keeps = Vec::new();
        let page_text = &mut self.page_text;
        let card_prims = &mut self.card_prims;
        let measure = &mut self.measure;
        let picker_open = self.picker.is_open();
        let picker_owner = self.picker_owner;

        let paper = f.theme.ui_style("page_paper", &[]);
        let sep_c = paper.stroke.color.0;
        let desk = f.theme.global.background.0;
        let grip_c = f.theme.ui_style("scroll", &[]).fill.0;
        let btn_style = f.theme.ui_style("button", &[]);
        let btn_h = ui.size("button")[1];
        let icon_sz = ui.size("enter_btn");
        let drop_icon_w = ui.size("icon")[0];
        let spec_panel = f.theme.transition("panel");
        let spec_pop = f.theme.transition("pop");
        let ai_demo_look = f.theme.frame_looks.get("ai_demo");

        // 2) 自底向上绘制所有未最小化小窗。
        for w in &mut self.windows {
            if w.minimized {
                w.clear_drags();
                continue;
            }
            let wid = w.id;
            let is_active = active_wid == Some(wid);

            // 默认逻辑尺寸与位置
            let (def_w, def_h) = match &w.content {
                Content::Demo { .. } => (max_w * rule.demo, max_h * rule.demo),
                Content::Read { .. } => (
                    (f.win[0] * (1.0 - f.theme.ui.read.split) - pad * 2.0).clamp(rule.read_min_w * d, max_w),
                    (f.win[1] - pad * 2.0).min(max_h),
                ),
                Content::Board { .. } => ((rule.default_size[0] * d).min(max_w), (rule.default_size[1] * d).min(max_h)),
                Content::Card { .. } => ((rule.card_size[0] * d).min(max_w), (rule.card_size[1] * d).min(max_h)),
            };

            // 拖拽标题栏移动 / 拖右下角改大小（全屏和飞出期间不响应）
            if !f.input.down || !is_active || w.fullscreen || w.keeping {
                w.moving = None;
                w.resizing = None;
            } else if let Some((start_p, start_sz)) = w.resizing
                && let Some(p) = f.input.pointer
            {
                let nw = (start_sz[0] + (p[0] - start_p[0]) / d).clamp(rule.min_size[0], max_w / d);
                let nh = (start_sz[1] + (p[1] - start_p[1]) / d).clamp(rule.min_size[1], max_h / d);
                w.size = Some([nw, nh]);
            } else if let Some((start_p, start_pos)) = w.moving
                && let Some(p) = f.input.pointer
            {
                let cur_w = w.size.map_or(def_w, |s| (s[0] * d).clamp(min_w, max_w));
                let nx = (start_pos[0] + (p[0] - start_p[0]) / d).clamp(0.0, ((f.win[0] - cur_w) / d).max(0.0));
                let ny = (start_pos[1] + (p[1] - start_p[1]) / d).clamp(0.0, ((f.win[1] - head_h) / d).max(0.0));
                w.pos = Some([nx, ny]);
            } else if f.input.pressed
                && !picker_open
                && let Some(p) = f.input.pointer
            {
                if contains(w.grip_rect, p) {
                    let cur = w.size.unwrap_or([def_w / d, def_h / d]);
                    w.resizing = Some((p, cur));
                } else if contains(w.head_rect, p) {
                    // 点在标题栏非按钮区 → 开始拖动窗口
                    let cur_pos = w.pos.unwrap_or([w.panel_rect[0] / d, w.panel_rect[1] / d]);
                    w.moving = Some((p, cur_pos));
                }
            }

            let target_rect: Rect = if w.keeping {
                // 保留演示窗：缩小飞向可用区中央（随后关闭，落地成主地图上的区域）。
                let cx = (f.area[0] + f.area[2]) * 0.5;
                let cy = (f.area[1] + f.area[3]) * 0.5;
                let half_w = rule.grip * d;
                [cx - half_w, cy - half_w, cx + half_w, cy + half_w]
            } else if w.fullscreen {
                [f.area[0] + pad, f.area[1] + pad, f.area[2] - pad, f.area[3] - pad]
            } else {
                let (rw, rh) = match w.size {
                    Some([cw, ch]) => ((cw * d).clamp(min_w, max_w), (ch * d).clamp(min_h, max_h)),
                    None => (def_w, def_h),
                };
                let (x0, y0) = match w.pos {
                    Some([px, py]) => (
                        (px * d).clamp(0.0, (f.win[0] - rw).max(0.0)),
                        (py * d).clamp(0.0, (f.win[1] - head_h).max(0.0)),
                    ),
                    None if w.is_read() => (
                        (f.win[0] - rw - pad).max(f.area[0] + pad * 0.5),
                        (f.win[1] - rh) * 0.5,
                    ),
                    None => {
                        let off = if w.is_demo() { 0.0 } else { (w.slot as f32) * rule.cascade * d };
                        let bx = f.area[0] + (f.area[2] - f.area[0] - rw) * 0.5 + off;
                        let by = f.area[1] + (f.area[3] - f.area[1] - rh) * 0.5 + off;
                        (
                            bx.clamp(f.area[0] + pad * 0.5, (f.win[0] - rw - pad * 0.5).max(f.area[0])),
                            by.clamp(f.area[1] + pad * 0.5, (f.win[1] - rh - pad * 0.5).max(f.area[1])),
                        )
                    }
                };
                [x0, y0, x0 + rw, y0 + rh]
            };

            w.rect_anim.reduced = f.reduced;
            w.veil_anim.reduced = f.reduced;
            let dragging = w.moving.is_some() || w.resizing.is_some();
            let panel = if dragging || !w.seeded {
                w.seeded = true;
                // 拖动/缩放期间直接贴手，顺便把动效轨道锚在当前值。
                w.rect_anim.drive(wid, target_rect, kb_theme::Transition { ms: 0.0, ease: kb_theme::Ease::Linear }, f.now)
            } else {
                w.rect_anim.drive(wid, target_rect, spec_panel, f.now)
            };
            let rect_moving = w.rect_anim.sweep();
            animating |= rect_moving;

            let veil_alpha = if w.is_demo() {
                let goal = if w.keeping { 0.0 } else { 1.0 };
                let a = w.veil_anim.drive(wid, goal, spec_pop, f.now);
                animating |= w.veil_anim.sweep();
                a
            } else {
                0.0
            };

            if w.keeping && !rect_moving {
                finished_keeps.push(wid);
                continue;
            }

            let [x0, y0, x1, y1] = panel;
            let pw = (x1 - x0).max(1.0);
            let canvas: Rect = [x0, y0 + head_h, x1, y1];
            let grip_r: Rect = [x1 - grip, y1 - grip, x1, y1];

            // 右上角按钮组（从右往左排）：关闭、全屏/还原、最小化、（演示窗有内容时多一颗「保留」）。
            let demo_keep_node = w.demo_node(f.snap);
            let btn_y = y0 + (head_h - icon_sz[1]) * 0.5;
            let close_r: Rect = [x1 - pad * 0.5 - icon_sz[0], btn_y, x1 - pad * 0.5, btn_y + icon_sz[1]];
            let full_r: Rect = [close_r[0] - gap - icon_sz[0], btn_y, close_r[0] - gap, btn_y + icon_sz[1]];
            let min_r: Rect = [full_r[0] - gap - icon_sz[0], btn_y, full_r[0] - gap, btn_y + icon_sz[1]];
            let keep_r: Option<Rect> = demo_keep_node.map(|_| [min_r[0] - gap - icon_sz[0], btn_y, min_r[0] - gap, btn_y + icon_sz[1]]);
            let right_edge = keep_r.map_or(min_r[0], |r| r[0]) - gap;

            // 标题栏左侧：演示窗/读书白板是切换器按钮，普通区域/卡片是纯标题字。
            let title_text = w.title(f.snap, f.target);
            let switch_r: Option<Rect> = w.picker_mode().map(|_| {
                let btn_w = (measure::width(&title_text, btn_style.title.size, btn_style.title.tracking) * d + drop_icon_w + pad * 2.0)
                    .min(pw * rule.title_max)
                    .min((right_edge - x0 - pad * 0.5).max(icon_sz[0]));
                [x0 + pad * 0.5, y0 + (head_h - btn_h) * 0.5, x0 + pad * 0.5 + btn_w, y0 + (head_h + btn_h) * 0.5]
            });
            let drag_left = switch_r.map_or(x0, |r| r[2] + gap);
            w.panel_rect = panel;
            w.head_rect = [drag_left, y0, right_edge.max(drag_left), y0 + head_h];
            w.canvas_rect = canvas;
            w.grip_rect = grip_r;

            // 3) 准备内容图元（白板 Stage 或 卡片 Page）。
            let is_demo = w.is_demo();
            let mut board_frame = None;
            let mut card_ready = false;
            let mut stage_view_for_dots: Option<Viewport> = None;

            match &mut w.content {
                Content::Card { node, inst, fetch, scroll, content_h, photos } => {
                    let origin = inst.map_or(Origin::Inbox, Origin::Card);
                    let _ = fetch.poll(*node, origin, f.snap, f.theme, None, f.root);
                    animating |= fetch.busy();
                    if let Some(doc) = fetch.doc().cloned() {
                        card_prims.clear();
                        let local_rect: Rect = [0.0, 0.0, (canvas[2] - canvas[0]).max(1.0), (canvas[3] - canvas[1]).max(1.0)];
                        let over = f.input.pointer.filter(|&p| is_active && contains(canvas, p) && !picker_open).map(|p| [p[0] - canvas[0], p[1] - canvas[1]]);
                        let sheet_in = Sheet {
                            rect: local_rect,
                            settled: local_rect,
                            mode: PageMode::Focus,
                            scroll: *scroll,
                            alpha: 1.0,
                            dpr: d,
                            screen_h: local_rect[3],
                            edit: None,
                            folded: None,
                            pointer: over,
                            sounds: f.sounds,
                        };
                        let drawn = page::paint(card_prims, f.theme, &doc, &sheet_in, page_text, photos);
                        *content_h = drawn.height;
                        let max_s = (*content_h - local_rect[3]).max(0.0);
                        if *scroll > max_s {
                            *scroll = max_s;
                        }
                        card_ready = true;
                    }
                }
                _ => {
                    let (frame_id, book_region) = w.board_target(f.snap);
                    let show_key = frame_id.or(book_region);
                    let cw = (canvas[2] - canvas[0]).max(1.0) as f64;
                    let ch = (canvas[3] - canvas[1]).max(1.0) as f64;
                    let stage = w.stage.get_or_insert_with(|| {
                        Stage::new(Board::new(f.space_cfg), Viewport { pan: [0.0, 0.0], zoom: 1.0, size: [cw, ch], dpr: d as f64 })
                    });
                    stage.view.size = [cw, ch];
                    stage.view.dpr = d as f64;
                    stage.take_built();

                    // 老库 Region 读书白板：按该区域过滤快照，绝不把整张根空间画进来。
                    let draw_snap: Arc<Snapshot> = if let Some(rid) = book_region {
                        let need = w.region_snap.as_ref().is_none_or(|rs| rs.region != rid || rs.rev != f.snap.rev);
                        if need {
                            w.region_snap = Some(RegionSnap { region: rid, rev: f.snap.rev, snap: Arc::new(filter_region(f.snap, rid)) });
                        }
                        w.region_snap.as_ref().expect("刚建好").snap.clone()
                    } else {
                        w.region_snap = None;
                        f.snap.clone()
                    };

                    if show_key != w.opened_key {
                        if let Some(fid) = frame_id {
                            if let Some(c) = stage.board.drawn()
                                && stage.camera.open_here(fid, f64::from(f.theme.ai_demo.fill), [0.0, 0.0, cw, ch], &mut stage.view, c)
                            {
                                w.opened_key = Some(fid);
                            }
                        } else if let Some(rid) = book_region {
                            if let Some(c) = stage.board.drawn() {
                                stage.camera.home();
                                stage.camera.fit_region(rid, &stage.view, c, [0.0, 0.0, cw, ch], f.now, f.theme);
                                w.opened_key = Some(rid);
                            }
                        } else {
                            w.opened_key = None;
                        }
                    }

                    // 画布拖拽平移
                    if !f.input.down || !is_active || w.resizing.is_some() || w.moving.is_some() || w.keeping {
                        w.panning = None;
                    } else if !picker_open
                        && let Some(p) = f.input.pointer
                        && contains(canvas, p)
                        && (w.fullscreen || !contains(grip_r, p))
                    {
                        let p64 = [p[0] as f64, p[1] as f64];
                        if let Some(prev) = w.panning {
                            let scale = stage.view.zoom * stage.view.dpr;
                            if scale > 0.0 {
                                stage.view.pan[0] -= (p64[0] - prev[0]) / scale;
                                stage.view.pan[1] -= (p64[1] - prev[1]) / scale;
                            }
                        }
                        w.panning = Some(p64);
                    }

                    stage.begin(f.now, f.reduced);
                    let board_ui = BoardUi {
                        cursor: f.input.pointer.filter(|&p| is_active && contains(canvas, p) && !picker_open).map(|p| [p[0] - canvas[0], p[1] - canvas[1]]),
                        ..Default::default()
                    };
                    let fr = if show_key.is_some() {
                        Some(stage.draw(&draw_snap, f.theme, &board_ui, f.now))
                    } else {
                        None
                    };
                    let need_open = show_key.is_some() && show_key != w.opened_key;
                    animating |= need_open || fr.as_ref().is_some_and(|x| x.animating) || stage.camera.flying();
                    stage_view_for_dots = Some(stage.view);
                    board_frame = fr;
                }
            }

            // 4) 输出图元与标题栏控件。
            let round = sheet::radius(&paper, d, panel);
            let shape = sheet::corner(paper.corner, round, panel, f.theme.lod.corner * d);
            let (sizing, moving, panning, fullscreen) = (w.resizing.is_some(), w.moving.is_some(), w.panning.is_some(), w.fullscreen);
            let head_r = w.head_rect;
            let picker_on_me = picker_open && picker_owner == Some(wid);

            ui.layer(COVER, |ui| {
                if sizing {
                    ui.cursor_hold(Cursor::ResizeNwSe);
                } else if moving || panning {
                    ui.cursor_hold(Cursor::Grabbing);
                }
                if !fullscreen {
                    ui.cursor_over(grip_r, Cursor::ResizeNwSe);
                    ui.cursor_over(head_r, Cursor::Grab);
                }
                if is_demo && veil_alpha > 0.0 {
                    ui.prims([Prim::Fill { rect: full, radius: 0.0, corner: 1.0, color: rule.veil.alpha(veil_alpha) }]);
                }
                ui.surface(win_id(wid, "panel"), panel, "page_paper");

                // 内容区按纸圆角裁剪，底部两角与纸面贴齐。
                let canvas_bg = if is_demo {
                    ai_demo_look
                        .and_then(|l| match l.fill {
                            kb_theme::ColorRef::Rgba(c) => Some(c.0),
                            kb_theme::ColorRef::Slot(_) => None,
                        })
                        .unwrap_or(desk)
                } else {
                    desk
                };
                ui.prims([
                    Prim::Clip { rect: panel, radius: round, corner: shape },
                    Prim::Fill { rect: canvas, radius: 0.0, corner: 1.0, color: canvas_bg },
                ]);
                // 演示窗底纹：沿用 [frame.look.ai_demo] 淡紫点格。
                if is_demo
                    && let Some(look) = ai_demo_look
                {
                    let (unit, origin) = stage_view_for_dots.map_or((d, [0.0, 0.0]), |v| {
                        ((v.zoom * v.dpr) as f32, [v.pan[0] as f32, v.pan[1] as f32])
                    });
                    let mut dots = Vec::new();
                    surface::paint(&mut dots, canvas, [0.0, 1.0], &look.surface, Ruler { unit, origin }, d, 1.0);
                    ui.prims(dots);
                }
                if let Some(fr) = board_frame {
                    let mut prims = Vec::with_capacity(fr.list.items.len() + 2);
                    let local = [0.0, 0.0, canvas[2] - canvas[0], canvas[3] - canvas[1]];
                    prims.push(Prim::Layer { clip: local, alpha: 1.0, transform: [1.0, 0.0, 0.0, 1.0, canvas[0], canvas[1]] });
                    prims.extend(fr.list.items);
                    prims.push(Prim::Unlayer);
                    ui.prims(prims);
                } else if card_ready {
                    let mut prims = Vec::with_capacity(card_prims.len() + 2);
                    let local = [0.0, 0.0, canvas[2] - canvas[0], canvas[3] - canvas[1]];
                    prims.push(Prim::Layer { clip: local, alpha: 1.0, transform: [1.0, 0.0, 0.0, 1.0, canvas[0], canvas[1]] });
                    prims.extend(card_prims.drain(..));
                    prims.push(Prim::Unlayer);
                    ui.prims(prims);
                }
                ui.prims([Prim::Unclip]);

                // 标题栏分隔线
                ui.prims([Prim::Fill { rect: [x0, canvas[1] - d, x1, canvas[1]], radius: 0.0, corner: 1.0, color: sep_c }]);
                if let Some(sw_r) = switch_r {
                    ui.drop_trigger(win_id(wid, "switch"), sw_r, &title_text, picker_on_me, false);
                } else {
                    let title_r: Rect = [x0 + pad * 0.5, y0, right_edge.max(x0 + pad), y0 + head_h];
                    ui.label(title_r, &title_text, "button");
                }

                // 标题栏右侧按钮：保留（仅演示窗）、最小化、全屏切换、关闭
                if let Some(kr) = keep_r {
                    ui.icon_button_as(win_id(wid, "keep"), kr, Icon::Check, "enter_btn", Flags::default());
                    ui.hover_tag(win_id(wid, "keep_tag"), kr, [(kr[0] + kr[2]) * 0.5, y0 - gap], "保留", "toolbar_tag", measure);
                }
                ui.icon_button_as(win_id(wid, "min"), min_r, Icon::ChevronDown, "enter_btn", Flags::default());
                ui.hover_tag(win_id(wid, "min_tag"), min_r, [(min_r[0] + min_r[2]) * 0.5, y0 - gap], "最小化", "toolbar_tag", measure);
                let full_icon = if fullscreen { Icon::Half } else { Icon::Expand };
                let full_tip = if fullscreen { "小窗" } else { "全屏" };
                ui.icon_button_as(win_id(wid, "full"), full_r, full_icon, "enter_btn", Flags::default());
                ui.hover_tag(win_id(wid, "full_tag"), full_r, [(full_r[0] + full_r[2]) * 0.5, y0 - gap], full_tip, "toolbar_tag", measure);
                ui.icon_button_as(win_id(wid, "close"), close_r, Icon::Close, "enter_btn", Flags::default());

                // 右下角缩放斜线抓手（全屏时隐藏）
                if !fullscreen {
                    let gx = grip_r[2] - rule.grip_inset * d;
                    let gy = grip_r[3] - rule.grip_inset * d;
                    let gl = rule.grip_long * d;
                    let gs = rule.grip_short * d;
                    let gw = rule.grip_width * d;
                    ui.prims([
                        Prim::Line { points: vec![[gx - gl, gy], [gx, gy - gl]], color: grip_c, width: gw },
                        Prim::Line { points: vec![[gx - gs, gy], [gx, gy - gs]], color: grip_c, width: gw },
                    ]);
                }

                ui.claim(if is_demo { full } else { panel });
            });
        }

        for wid in finished_keeps {
            self.close_id(wid);
        }

        // 5) 贴底最小化小条：所有最小化的小窗并排居中贴在可用区底部，点一下恢复并置顶。
        let minimized: Vec<(u64, String)> = self
            .windows
            .iter()
            .filter(|w| w.minimized)
            .map(|w| (w.id, w.title(f.snap, f.target)))
            .collect();
        if !minimized.is_empty() {
            let bar_style = f.theme.ui_style("window_bar", &[]);
            let bar_sz = ui.size("window_bar");
            let bar_h = bar_sz[1];
            let max_bw = rule.tray_max_w * d;
            let widths: Vec<f32> = minimized
                .iter()
                .map(|(_, t)| (measure::width(t, bar_style.title.size, bar_style.title.tracking) * d + bar_style.padding * d * 2.0).clamp(bar_sz[0] * 0.5, max_bw))
                .collect();
            let total_w: f32 = widths.iter().sum::<f32>() + gap * (widths.len().saturating_sub(1) as f32);
            let mut x = ((f.area[0] + f.area[2] - total_w) * 0.5).max(f.area[0] + pad);
            let y1 = f.area[3] - pad;
            let y0 = y1 - bar_h;
            ui.layer(COVER, |ui| {
                for ((wid, title), bw) in minimized.into_iter().zip(widths) {
                    let r: Rect = [x, y0, x + bw, y1];
                    ui.button_as(bar_id(wid), r, None, &title, "window_bar", Flags::default());
                    ui.claim(r);
                    x += bw + gap;
                }
            });
        }

        // 6) 选白板弹层（居中盖整窗，摆在所有小窗之上）。
        if let Some(owner_id) = self.picker_owner
            && let Some(owner) = self.windows.iter().find(|w| w.id == owner_id && !w.minimized)
            && let Some(mode) = owner.picker_mode()
        {
            let (current_choice, book_title) = match &owner.content {
                Content::Demo { .. } => {
                    let (label, _) = target::label(f.target, f.snap);
                    let ch = match f.target {
                        Target::NewDemo | Target::Session => Choice::NewDemo,
                        Target::Main => Choice::Main,
                        Target::Board(id) => Choice::Board { id, name: label },
                    };
                    (ch, None)
                }
                Content::Read { book_title, choice, .. } => (choice.clone(), Some(book_title.as_str())),
                _ => unreachable!("只有演示窗和读书白板有切换器"),
            };
            self.picker.frame(ui, f.theme, d, f.win, f.input.pointer, f.snap, f.space_cfg, mode, &current_choice, book_title);
            animating |= self.picker.busy();
        }

        animating
    }

    /// 处理小窗标题栏按钮、最小化条点击与选白板弹层事件。
    pub fn handle(&mut self, events: &[Event], snap: &Snapshot) -> Option<Action> {
        if self.windows.is_empty() {
            return None;
        }
        if let Some(choice) = self.picker.handle(events) {
            let mode = self
                .picker_owner
                .and_then(|oid| self.windows.iter().find(|w| w.id == oid))
                .and_then(|w| w.picker_mode())
                .unwrap_or(Mode::Demo);
            self.picker_owner = None;
            return Some(Action::Switch { mode, choice });
        }

        let mut close_wid = None;
        let mut restore_wid = None;
        let mut keep_action = None;

        for e in events {
            let Event::Clicked(clicked) = e else { continue };
            for w in &mut self.windows {
                if *clicked == bar_id(w.id) {
                    restore_wid = Some(w.id);
                    break;
                }
                if *clicked == win_id(w.id, "close") {
                    close_wid = Some(w.id);
                    break;
                }
                if *clicked == win_id(w.id, "min") {
                    w.minimized = true;
                    w.clear_drags();
                    if self.picker_owner == Some(w.id) {
                        self.picker.close();
                        self.picker_owner = None;
                    }
                    break;
                }
                if *clicked == win_id(w.id, "full") {
                    w.fullscreen = !w.fullscreen;
                    w.clear_drags();
                    break;
                }
                if *clicked == win_id(w.id, "switch") {
                    if self.picker.is_open() && self.picker_owner == Some(w.id) {
                        self.picker.close();
                        self.picker_owner = None;
                    } else {
                        self.picker_owner = Some(w.id);
                        if !self.picker.is_open() {
                            self.picker.toggle();
                        }
                    }
                    break;
                }
                if *clicked == win_id(w.id, "keep")
                    && let Some(board_node) = w.demo_node(snap)
                {
                    w.keeping = true;
                    w.clear_drags();
                    keep_action = Some(Action::KeepDemo(board_node));
                    break;
                }
            }
        }

        if let Some(wid) = close_wid {
            self.close_id(wid);
        }
        if let Some(wid) = restore_wid
            && let Some(idx) = self.windows.iter().position(|w| w.id == wid)
        {
            self.windows[idx].minimized = false;
            self.bring_to_front(idx);
        }
        keep_action
    }

    /// egui 通道：选白板弹层搜索框打字。
    pub fn field(&mut self, ctx: &egui::Context, theme: &Theme, dpr: f32) {
        if self.picker.is_open() {
            self.picker.field(ctx, theme, dpr);
        }
    }
}

/// 构造只含指定 `region` 实例的过滤快照（仅给老库 Region 读书白板用，避免把整张根空间画进小窗）。
fn filter_region(snap: &Snapshot, region: Id) -> Snapshot {
    let mut out = snap.clone();
    out.instances.retain(|i| i.region == region);
    out.components.retain(|_, c| c.region == region);
    out
}

/// 判断某个目标白板是否属于收集盒里的独立演示板（true = 弹演示小窗；false = 主地图上的白板，直接跳转）。
pub fn is_standalone(snap: &Snapshot, target: Target) -> bool {
    match target {
        Target::Session | Target::NewDemo => true,
        Target::Main => false,
        Target::Board(id) => is_demo_board(snap, id),
    }
}

/// 判断某个具体 board id 是否是独立演示板。
pub fn is_demo_board(snap: &Snapshot, id: Id) -> bool {
    demo::frame(snap, id).is_some()
        || snap.instance(id).and_then(|i| snap.nodes.get(&i.node)).is_some_and(demo::is_demo)
}

/// 找不到指定 id 时，返回快照里最近一块演示板（若有）。
pub fn latest_demo(snap: &Snapshot) -> Option<Id> {
    snap.nodes.values().filter(|n| demo::is_demo(n) && demo::frame(snap, n.id).is_some()).map(|n| n.id).max()
}

#[cfg(test)]
mod tests {
    use kb_domain::{Id, Snapshot};
    use kb_ui::Event;

    use super::{FloatWindows, bar_id, win_id};

    fn id(n: u64) -> Id {
        Id(n as u128)
    }

    #[test]
    fn multi_window_open_bring_to_front_and_esc() {
        let mut fw = FloatWindows::default();
        assert!(!fw.is_open());

        fw.open_board(id(10), "区域 A".into());
        fw.open_card(id(20), Some(id(21)));
        fw.open_demo(None);
        assert_eq!(fw.windows.len(), 3);
        // 最后打开的在最顶层
        assert!(fw.windows.last().unwrap().is_demo());

        // 再次打开已开的区域 A：不重复建窗，而是置顶
        fw.open_board(id(10), "区域 A".into());
        assert_eq!(fw.windows.len(), 3);
        assert!(matches!(fw.windows.last().unwrap().content, super::Content::Board { frame, .. } if frame == id(10)));

        // Esc 逐个关掉最顶层
        assert!(fw.esc());
        assert_eq!(fw.windows.len(), 2);
        assert!(fw.windows.last().unwrap().is_demo());

        assert!(fw.esc());
        assert_eq!(fw.windows.len(), 1);
        assert!(fw.esc());
        assert!(!fw.is_open());
        assert!(!fw.esc());
    }

    #[test]
    fn minimize_restore_fullscreen_and_esc_skips_minimized() {
        let mut fw = FloatWindows::default();
        let snap = Snapshot::default();
        fw.open_board(id(10), "区域 A".into());
        fw.open_card(id(20), None);
        let top_id = fw.windows[1].id;
        let low_id = fw.windows[0].id;

        // 全屏切换
        assert!(!fw.windows[1].fullscreen);
        fw.handle(&[Event::Clicked(win_id(top_id, "full"))], &snap);
        assert!(fw.windows[1].fullscreen);
        fw.handle(&[Event::Clicked(win_id(top_id, "full"))], &snap);
        assert!(!fw.windows[1].fullscreen);

        // 最小化顶层窗口
        fw.handle(&[Event::Clicked(win_id(top_id, "min"))], &snap);
        assert!(fw.windows[1].minimized);
        assert!(fw.has_visible());

        // Esc 跳过已最小化的，关掉可见的底层窗口
        assert!(fw.esc());
        assert_eq!(fw.windows.len(), 1);
        assert_eq!(fw.windows[0].id, top_id);
        assert!(fw.windows[0].minimized);
        assert!(!fw.has_visible());

        // 全部最小化时 Esc 返回 false（不吞掉主地图的 Esc）
        assert!(!fw.esc());

        // 点最小化小条恢复并置顶
        fw.open_board(id(30), "区域 B".into());
        assert_eq!(fw.windows.len(), 2);
        let _ = low_id;
        fw.handle(&[Event::Clicked(bar_id(top_id))], &snap);
        assert_eq!(fw.windows.last().unwrap().id, top_id);
        assert!(!fw.windows.last().unwrap().minimized);
    }

    #[test]
    fn click_lower_window_brings_it_to_front() {
        let mut fw = FloatWindows::default();
        fw.open_board(id(10), "A".into());
        fw.open_board(id(11), "B".into());
        let first_id = fw.windows[0].id;
        fw.windows[0].panel_rect = [50.0, 50.0, 400.0, 350.0];
        fw.windows[1].panel_rect = [300.0, 50.0, 700.0, 350.0];

        // 点在只属于底层窗口 A 的区域 (100, 100) → A 置顶
        assert!(fw.press_at([100.0, 100.0]));
        assert_eq!(fw.windows.last().unwrap().id, first_id);

        // 打开演示窗后，点在窗外蒙层区域 → 关闭演示窗
        fw.open_demo(None);
        fw.windows.last_mut().unwrap().panel_rect = [200.0, 100.0, 900.0, 600.0];
        assert!(fw.windows.last().unwrap().is_demo());
        assert!(!fw.press_at([10.0, 10.0]));
        assert!(!fw.windows.iter().any(|w| w.is_demo()));
    }
}
