//! 浮窗（主人起的名字，design/map.md 第 7 节）：对照看卡片/区域、收集盒单张白板、阅读页读书白板、AI 演示窗共用这一个部件。
//! - 支持同时开多个，点击任一浮窗自动置顶，Esc 先收起选白板弹层、再关最顶层浮窗；
//! - 统一窗口交互：标题栏拖动移动、右下角拖拽改大小、放大 / 还原、最小化为右边竖排小条（点击恢复）、关闭；标题写白板名；
//! - 仅演示窗开背景微暗蒙层，画布底沿用 `[frame.look.ai_demo]` 淡紫点格，标题栏带「保留」钮（走 `demo_steps::keep` + `kb_layout::room` 找空位）并缩小飞出；
//! - 区域 / 单张 / 演示板 / 读书白板用独立 `Stage`（body_board.rs），单张卡片对照看复用 `kb_scene::page::paint`（body_card.rs）。
//!
//! 分工：win.rs 单窗状态，place.rs 摆位与动效，chrome.rs 外壳绘制，这里是管理器（开、关、置顶、事件、逐窗编排）。
//! 尺寸、留白、抓手与蒙层全部来自主题 `[ui.window]`，动效走 `kb-motion`。

mod body_board;
mod body_card;
mod body_memo;
mod chrome;
mod place;
mod win;

use std::{path::Path, sync::Arc};

use kb_ai::Target;
use kb_domain::{Id, Snapshot, demo};
use kb_scene::{
    draw::{Prim, Rect},
    skins::Sounds,
    space::Config as SpaceConfig,
};
use kb_theme::Theme;
use kb_ui::{Event, Input, Ui, geom::contains};

use crate::{
    board_picker::{BoardPicker, Choice, Mode},
    chat::target,
    measure::Measure,
    page_doc::DocFetch,
    ops::Request,
    page_text::PageText,
};
use chrome::{Bar, Inside};
use win::{Content, FloatWin, bar_id, win_id};

/// 盖层页要开的小窗：一张卡，或这张卡所在的白板。
#[derive(Clone, Copy, Debug)]
pub enum Peek {
    Card(Id),
    Board(Id),
}

/// 浮窗里这一帧需要主界面执行的动作。
pub enum Action {
    /// 用户在演示窗 / 读书白板浮窗左上角切换器里选了新白板。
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
    /// 主白板的区域名（`[space] default_board`），白板选择器里"主地图"对的是它。
    pub main_board: &'a str,
    pub sounds: Sounds<'a>,
    /// 浮窗白板的后台缓存做好后用它叫窗口重画；离屏截图没有窗口（None），白板缓存当场建。
    pub window: Option<&'a Arc<winit::window::Window>>,
}

/// 浮窗管理器：统一维护全部已开浮窗的堆叠顺序、选白板弹层与卡片排版器。
pub struct FloatWindows {
    windows: Vec<FloatWin>,
    next_id: u64,
    picker: BoardPicker,
    picker_owner: Option<u64>,
    page_text: PageText,
    measure: Measure,
    card_prims: Vec<Prim>,
    /// 关掉的「记一笔」窗里写下的卡请求，等外壳取走发出去（关窗的路不止一条：×、Esc、切页、退出）。
    written: Vec<Request>,
    /// 上一帧最小化小条各项的矩形（小条画在浮窗之上：指针在里面时，下面的浮窗不该被点到、拖到）。
    tray_rects: Vec<kb_ui::Rect>,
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
            written: Vec::new(),
            tray_rects: Vec::new(),
        }
    }
}

impl FloatWindows {
    /// 是否有任意浮窗存在。
    #[cfg(test)]
    pub fn is_open(&self) -> bool {
        !self.windows.is_empty()
    }

    /// 是否有未最小化的阅读读书白板浮窗正在显示。
    pub fn has_read_open(&self) -> bool {
        self.windows.iter().any(|w| w.is_read() && !w.minimized)
    }

    /// 是否有未最小化的浮窗正在显示（滚轮归属判断前的快速出口）。
    pub fn has_any(&self) -> bool {
        self.windows.iter().any(|w| !w.minimized)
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

    /// 指针按下时置顶命中的最顶层浮窗；若未命中任一浮窗且有演示窗开着，则关闭演示窗（点蒙层关闭）。返回是否命中了浮窗。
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

    /// 指针是不是在最小化小条的某一项上（上一帧的位置）。
    fn on_tray(&self, p: [f32; 2]) -> bool {
        self.tray_rects.iter().any(|r| contains(*r, p))
    }

    /// 新开一个浮窗并放在最上面。
    fn push(&mut self, content: Content) {
        let id = self.alloc_id();
        let slot = self.windows.len();
        self.windows.push(FloatWin::new(id, content, slot));
    }

    /// 已开的那个浮窗（`pred` 认得的）收起拖动状态并置顶；没有就返回 false。
    fn raise(&mut self, pred: impl Fn(&FloatWin) -> bool) -> bool {
        let Some(idx) = self.windows.iter().position(pred) else { return false };
        self.windows[idx].clear_drags();
        self.windows[idx].minimized = false;
        self.windows[idx].keeping = false;
        self.bring_to_front(idx);
        true
    }

    /// 打开或切到 AI 演示窗。
    pub fn open_demo(&mut self, board: Option<Id>) {
        self.close_picker();
        if self.raise(|w| w.is_demo()) {
            let w = self.windows.last_mut().expect("刚置顶");
            if let Content::Demo { board: cur } = &mut w.content
                && *cur != board
            {
                *cur = board;
                w.opened_key = None;
            }
            return;
        }
        self.push(Content::Demo { board });
    }

    /// 打开或更新阅读页读书白板浮窗。
    pub fn open_book_board(&mut self, book_title: String, region: Option<Id>) {
        self.close_picker();
        if self.raise(|w| w.is_read()) {
            let w = self.windows.last_mut().expect("刚置顶");
            if let Content::Read { book_title: bt, board, choice } = &mut w.content {
                *bt = book_title;
                *choice = Choice::Book;
                if *board != region {
                    *board = region;
                    w.opened_key = None;
                }
            }
            return;
        }
        self.push(Content::Read { book_title, board: region, choice: Choice::Book });
    }

    /// 在浮窗里打开一块白板（框实例）：还没保留的演示板走演示窗，别的开普通白板窗（已开同一块则置顶）。
    /// 点卡、跳转、聊天三处都从这一个入口进（"主地图上的白板直接飞过去"那个判断留在各自的调用处）。
    pub fn open_frame(&mut self, snap: &Snapshot, frame: Id) {
        if demo::is_board(snap, frame) {
            self.open_demo(Some(frame));
        } else if !self.raise(|w| matches!(w.content, Content::Board { frame: f } if f == frame)) {
            self.push(Content::Board { frame });
        }
    }

    /// 盖层页（闪卡复习）里开的小窗：落在右边，不离开那一页。
    pub fn peek(&mut self, snap: &Snapshot, what: Peek) {
        match what {
            Peek::Card(node) => self.open_card(node, kb_domain::board::placed(snap, node).next().map(|i| i.id)),
            Peek::Board(node) => {
                let Some(inst) = kb_domain::board::placed(snap, node).next().map(|i| i.id) else { return };
                // 已开着的"看白板"小窗改指这一张，不一张一扇地堆。
                if !self.raise(|w| matches!(w.content, Content::Locate { .. })) {
                    self.push(Content::Locate { inst });
                } else if let Some(w) = self.windows.last_mut() {
                    w.content = Content::Locate { inst };
                    w.opened_key = None;
                }
            }
        }
        self.close_picker();
        if let Some(w) = self.windows.last_mut() {
            w.beside = true;
        }
    }

    /// 在浮窗中打开单张卡片对照看（已开同一张则置顶）。
    pub fn open_card(&mut self, node: Id, inst: Option<Id>) {
        if !self.raise(|w| matches!(w.content, Content::Card { node: n, .. } if n == node)) {
            self.push(Content::Card { node, inst, fetch: DocFetch::default(), scroll: 0.0, content_h: 0.0, photos: Vec::new() });
        }
    }

    /// 截图用：第一扇窗放大到全屏、最后一扇最小化成右边的小条。
    #[cfg(feature = "shots")] // 只有截图用
    pub fn shot_full_and_strip(&mut self) {
        let many = self.windows.len() > 1;
        if let (Some(first), true) = (self.windows.first_mut(), many) {
            first.fullscreen = true;
        }
        if let Some(last) = self.windows.last_mut() {
            last.minimized = true;
        }
    }

    /// 开「记一笔」小窗（已开就置顶）。
    pub fn open_memo(&mut self) {
        if !self.raise(|w| matches!(w.content, Content::Memo { .. })) {
            self.push(Content::Memo { text: String::new(), fresh: true });
        }
    }

    /// 关掉的「记一笔」窗写下的卡请求（取走）。
    pub fn take_written(&mut self) -> Vec<Request> {
        std::mem::take(&mut self.written)
    }

    /// 把开着的「记一笔」都关了（切页、退出前：字不丢），写下的进 `take_written`。
    pub fn close_memos(&mut self) {
        self.close_where(|w| matches!(w.content, Content::Memo { .. }));
    }

    /// 关闭 AI 演示窗（切回主地图或主地图上的区域时）。
    pub fn close_demo(&mut self) {
        self.close_where(|w| w.is_demo());
    }

    /// 关闭阅读读书白板浮窗（切回主地图或再次点击读书白板钮时）。
    pub fn close_read(&mut self) {
        self.close_where(|w| w.is_read());
    }

    fn close_where(&mut self, pred: impl Fn(&FloatWin) -> bool) {
        if let Some(owner) = self.picker_owner
            && self.windows.iter().any(|w| w.id == owner && pred(w))
        {
            self.close_picker();
        }
        for w in self.windows.iter().filter(|w| pred(w)) {
            if let Content::Memo { text, .. } = &w.content {
                self.written.extend(body_memo::request(text));
            }
        }
        self.windows.retain(|w| !pred(w));
    }

    fn close_id(&mut self, wid: u64) {
        self.close_where(|w| w.id == wid);
    }

    /// Esc：先收起选白板弹层，再关闭最顶层未最小化的浮窗。
    pub fn esc(&mut self) -> bool {
        if self.close_picker() {
            return true;
        }
        let Some(top) = self.windows.iter().rev().find(|w| !w.minimized).map(|w| w.id) else { return false };
        self.close_id(top);
        true
    }

    /// 指针此刻是否落在任一浮窗或演示蒙层上（决定滚轮归浮窗还是主地图）。
    pub fn wants_wheel(&self, pointer: [f64; 2]) -> bool {
        if self.picker.is_open() {
            return true;
        }
        let pf = [pointer[0] as f32, pointer[1] as f32];
        self.windows.iter().any(|w| !w.minimized && (w.is_demo() || contains(w.panel_rect, pf)))
    }

    /// 滚轮：命中顶层浮窗画布时缩放白板或滚动卡片正文；命中浮窗外壳或演示蒙层时消费掉不穿到主地图。
    pub fn wheel(&mut self, pointer: [f64; 2], delta_y: f64, theme: &Theme) -> bool {
        if self.picker.is_open() {
            return true;
        }
        let pf = [pointer[0] as f32, pointer[1] as f32];
        let Some(w) = self.windows.iter_mut().rev().find(|w| !w.minimized && contains(w.panel_rect, pf)) else {
            return self.windows.iter().any(|w| !w.minimized && w.is_demo());
        };
        if contains(w.canvas_rect, pf) {
            match w.stage.as_mut() {
                Some(stage) => body_board::wheel(stage, w.canvas_rect, pointer, delta_y, theme),
                None => body_card::wheel(&mut w.content, w.canvas_rect, delta_y, theme.ui.window.wheel),
            }
        }
        true
    }

    /// 绘制全部浮窗，返回是否仍在动画或后台加载中。
    pub fn frame(&mut self, ui: &mut Ui, f: &In) -> bool {
        if self.windows.is_empty() {
            return false;
        }
        let lim = place::Limits::of(ui, f, self.windows.iter().any(|w| w.minimized));

        // 1) 点击置顶：按下时命中最顶层的浮窗就提至最前；点在演示窗蒙层空白处关闭该演示窗。
        if f.input.pressed
            && !self.picker.is_open()
            && let Some(p) = f.input.pointer
            && !self.on_tray(p)
        {
            self.press_at(p);
            if self.windows.is_empty() {
                return false;
            }
        }

        // 本帧只有最顶层命中的那个（或已经在拖 / 改大小 / 平移的那个）响应指针。
        let active_wid = self
            .windows
            .iter()
            .rev()
            .find(|w| !w.minimized && !w.keeping && (w.moving.is_some() || w.resizing.is_some() || w.panning.is_some()))
            .or_else(|| f.input.pointer.filter(|&p| !self.on_tray(p)).and_then(|p| self.windows.iter().rev().find(|w| !w.minimized && !w.keeping && contains(w.panel_rect, p))))
            .map(|w| w.id);

        let mut animating = false;
        let mut finished_keeps = Vec::new();
        let picker_open = self.picker.is_open();
        let picker_owner = self.picker_owner;

        // 2) 自底向上逐窗：摆位 -> 内容 -> 外壳。
        for w in &mut self.windows {
            if w.minimized {
                w.clear_drags();
                continue;
            }
            let active = active_wid == Some(w.id);
            let def = place::default_size(w, f, &lim);
            place::drag(w, f, &lim, active, picker_open, def);
            let shown = place::animate(w, f, place::target(w, f, &lim, def));
            animating |= shown.animating;
            if w.keeping && !shown.rect_moving {
                finished_keeps.push(w.id);
                continue;
            }
            let title = w.title(f.theme, f.snap, f.target);
            let bar = Bar::layout(ui, f, w, shown.panel, &lim, title);
            w.panel_rect = shown.panel;
            w.head_rect = bar.head;
            w.canvas_rect = bar.canvas;
            w.grip_rect = bar.grip;

            let (inside, view) = if matches!(w.content, Content::Card { .. }) {
                let (ready, busy) = body_card::paint(&mut w.content, f, bar.canvas, active, picker_open, &mut self.page_text, &mut self.card_prims);
                animating |= busy;
                (if ready { Inside::Card(&mut self.card_prims) } else { Inside::Empty }, None)
            } else if matches!(w.content, Content::Memo { .. }) {
                (Inside::Empty, None)
            } else {
                let drawn = body_board::draw(w, f, bar.canvas, bar.grip, active, picker_open);
                animating |= drawn.animating;
                (drawn.frame.map_or(Inside::Empty, Inside::Board), Some(drawn.view))
            };
            chrome::draw(ui, f, w, &bar, shown.panel, shown.veil, view, inside, picker_open && picker_owner == Some(w.id), &mut self.measure);
        }
        for wid in finished_keeps {
            self.close_id(wid);
        }

        // 3) 右边竖排的最小化小条。
        let tray = self.windows.iter().filter(|w| w.minimized).map(|w| (w.id, w.title(f.theme, f.snap, f.target))).collect();
        self.tray_rects = chrome::draw_tray(ui, f, &lim, tray);

        // 4) 选白板弹层（居中盖整窗，摆在所有浮窗之上）。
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
            self.picker.frame(ui, f.theme, f.dpr, f.win, f.input.pointer, f.snap, f.space_cfg, mode, &current_choice, book_title, f.main_board);
            animating |= self.picker.busy();
        }

        animating
    }

    /// 处理浮窗标题栏按钮与选白板弹层事件。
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
                } else if *clicked == win_id(w.id, "close") {
                    close_wid = Some(w.id);
                } else if *clicked == win_id(w.id, "min") {
                    w.minimized = true;
                    w.clear_drags();
                    if self.picker_owner == Some(w.id) {
                        self.picker.close();
                        self.picker_owner = None;
                    }
                } else if *clicked == win_id(w.id, "full") {
                    w.fullscreen = !w.fullscreen;
                    w.clear_drags();
                } else if *clicked == win_id(w.id, "switch") {
                    if self.picker.is_open() && self.picker_owner == Some(w.id) {
                        self.picker.close();
                        self.picker_owner = None;
                    } else {
                        self.picker_owner = Some(w.id);
                        if !self.picker.is_open() {
                            self.picker.toggle();
                        }
                    }
                } else if *clicked == win_id(w.id, "keep")
                    && let Some(board_node) = w.demo_node(snap)
                {
                    w.keeping = true;
                    w.clear_drags();
                    keep_action = Some(Action::KeepDemo(board_node));
                } else {
                    continue;
                }
                break;
            }
        }
        if let Some(wid) = close_wid {
            self.close_id(wid);
        }
        if let Some(idx) = restore_wid.and_then(|wid| self.windows.iter().position(|w| w.id == wid)) {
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
        // egui 打字区画在 kb-ui 所有内容之上：后面（更高层）的浮窗盖住了这块画布，就不显示它，免得透出来、抢点击。
        for i in 0..self.windows.len() {
            let w = &self.windows[i];
            if w.minimized || w.keeping || self.windows[i + 1..].iter().any(|o| !o.minimized && overlaps(o.panel_rect, w.canvas_rect)) {
                continue;
            }
            body_memo::show(ctx, &mut self.windows[i], theme, dpr);
        }
    }
}

/// 两个矩形有没有交叠。
fn overlaps(a: kb_ui::Rect, b: kb_ui::Rect) -> bool {
    a[0] < b[2] && b[0] < a[2] && a[1] < b[3] && b[1] < a[3]
}

/// 判断某个目标白板是否属于收集盒里的独立演示板（true = 弹演示窗；false = 主地图上的白板，直接跳转）。
pub fn is_standalone(snap: &Snapshot, target: Target) -> bool {
    match target {
        Target::Session | Target::NewDemo => true,
        Target::Main => false,
        Target::Board(id) => demo::is_board(snap, id),
    }
}

#[cfg(test)]
mod tests {
    use kb_domain::{Id, Snapshot};
    use kb_ui::Event;

    use super::{Content, FloatWindows, bar_id, win_id};

    fn id(n: u64) -> Id {
        Id(n as u128)
    }

    #[test]
    fn multi_window_open_bring_to_front_and_esc() {
        let mut fw = FloatWindows::default();
        assert!(!fw.is_open());

        fw.open_frame(&Snapshot::default(), id(10));
        fw.open_card(id(20), Some(id(21)));
        fw.open_demo(None);
        assert_eq!(fw.windows.len(), 3);
        // 最后打开的在最顶层
        assert!(fw.windows.last().unwrap().is_demo());

        // 再次打开已开的区域：不重复建窗，而是置顶
        fw.open_frame(&Snapshot::default(), id(10));
        assert_eq!(fw.windows.len(), 3);
        assert!(matches!(fw.windows.last().unwrap().content, Content::Board { frame } if frame == id(10)));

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
    fn minimize_restore_and_esc_skips_minimized() {
        let mut fw = FloatWindows::default();
        let snap = Snapshot::default();
        fw.open_frame(&snap, id(10));
        fw.open_card(id(20), None);
        let top_id = fw.windows[1].id;
        fw.handle(&[Event::Clicked(win_id(top_id, "min"))], &snap);
        assert!(fw.windows[1].minimized && fw.has_any());
        // Esc 跳过已最小化的，关掉可见的底层窗口；全最小化时不吞 Esc
        assert!(fw.esc());
        assert_eq!(fw.windows.len(), 1);
        assert!(!fw.has_any() && !fw.esc());
        fw.handle(&[Event::Clicked(bar_id(top_id))], &snap);
        assert!(!fw.windows[0].minimized);
    }

    #[test]
    fn fullscreen_toggle_and_close_by_click() {
        let mut fw = FloatWindows::default();
        let snap = Snapshot::default();
        fw.open_frame(&snap, id(10));
        fw.open_card(id(20), None);
        let top_id = fw.windows[1].id;

        assert!(!fw.windows[1].fullscreen);
        fw.handle(&[Event::Clicked(win_id(top_id, "full"))], &snap);
        assert!(fw.windows[1].fullscreen);
        fw.handle(&[Event::Clicked(win_id(top_id, "full"))], &snap);
        assert!(!fw.windows[1].fullscreen);

        fw.handle(&[Event::Clicked(win_id(top_id, "close"))], &snap);
        assert_eq!(fw.windows.len(), 1);
        assert!(fw.windows.iter().all(|w| w.id != top_id));
    }

    #[test]
    fn click_lower_window_brings_it_to_front() {
        let mut fw = FloatWindows::default();
        let snap = Snapshot::default();
        fw.open_frame(&snap, id(10));
        fw.open_frame(&snap, id(11));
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
