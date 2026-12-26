//! 浮窗（主人起的名字，design/map.md 第 7 节）：打开 / 编辑卡片、对照看区域、收集盒单张白板、AI 演示窗共用这一个统一部件。
//! - 支持同时开多个，点击任一浮窗自动置顶，点击窗外不关闭普通浮窗（只结束当前打字焦点），Esc 分层退出或关最顶层浮窗；
//! - 统一窗口交互：标题栏拖动移动、右下角拖拽改大小、真全屏 / 还原（放大后照常编辑且按钮布局一致）、最小化为右边竖排小条、关闭；
//! - 卡片窗（body_card.rs）全功能可编辑：Markdown 打字写回、手绘笔迹与画笔条、媒体插图、正面自动链接与背面关联翻转；
//! - 区域 / 单张 / 演示板用独立 `Stage`（body_board.rs）；仅演示窗开背景微暗蒙层并带「保留」钮。

mod body_board;
mod body_card;
mod picture;
mod chrome;
mod place;
mod win;

use std::{
    path::{Path, PathBuf},
    sync::Arc,
    time::Duration,
};

use kb_ai::Target;
use kb_domain::{Id, Snapshot, demo, media::Media};
use kb_scene::{
    draw::{Prim, Rect},
    skins::Sounds,
    space::Config as SpaceConfig,
};
use kb_theme::Theme;
use kb_ui::{Event, Input, Layer, Ui, geom::contains};

use crate::{
    board_picker::{BoardPicker, Choice},
    chat::target,
    measure::Measure,
    ops::Request,
    page_doc::Origin,
    page_keys::End,
    sketch::Sketcher,
};
use body_card::{CardAction, CardBody};
use chrome::{Bar, Inside};
use win::{Content, FloatWin, bar_id, win_id};

/// 盖层页要开的小窗：一张卡，或这张卡所在的白板。
#[derive(Clone, Copy, Debug)]
pub enum Peek {
    Source(Id),
    Card(Id),
    Board(Id),
}

/// 浮窗里这一帧需要主界面执行的动作。
pub enum Action {
    /// 用户在演示窗左上角切换器里选了新白板。
    Switch(Choice),
    /// 用户在演示窗标题栏点了「保留」：交给命令线程落进主地图空位（`demo_steps::keep`）。
    KeepDemo(Id),
    /// 卡片窗点了「在白板上看」：跳转定位到白板上的那张卡。
    Jump(Id),
    /// 卡片窗背面点了「添加连接」：叫出搜索浮层选定卡片连线。
    Connect(Id),
    /// 卡片窗点了「回原对话」：跳回生成此卡的 AI 对话。
    Chat(Id),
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
    /// 浮窗画在哪一层：平常是 `layers::FLOAT`；播放态里开卡片浮窗时为 `layers::PLAY`。
    pub layer: Layer,
    /// 画笔、颜色、粗细（白板那一份，和卡片浮窗共用）。
    pub sk: &'a Sketcher,
    /// 自动链接和反链（白板后台缓存那份）。
    pub mentions: Option<&'a Arc<kb_domain::Mentions>>,
    /// 浮窗白板的后台缓存做好后用它叫窗口重画；离屏截图没有窗口（None），白板缓存当场建。
    pub window: Option<&'a Arc<winit::window::Window>>,
}

/// 浮窗管理器：统一维护全部已开浮窗的堆叠顺序、选白板弹层与卡片写回队列。
pub struct FloatWindows {
    windows: Vec<FloatWin>,
    next_id: u64,
    picker: BoardPicker,
    picker_owner: Option<u64>,
    measure: Measure,
    card_prims: Vec<Prim>,
    /// 关掉的卡片窗尚未发出的写回请求，由外壳取走发出。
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

    /// 是否有未最小化的浮窗正在显示（滚轮归属判断前的快速出口）。
    pub fn has_any(&self) -> bool {
        self.windows.iter().any(|w| !w.minimized)
    }

    /// 最顶层未最小化的浮窗是否是一张正面的卡片窗（用于 Ctrl+V 贴图/文件）。
    pub fn active_card_front(&self) -> bool {
        self.top_visible().and_then(FloatWin::card).is_some_and(|c| !c.flipped)
    }

    /// 任一可见卡片窗是否正处于打字态（屏蔽白板快捷键、接管键盘）。
    pub fn typing(&self) -> bool {
        self.top_visible().and_then(FloatWin::card).is_some_and(|c| c.typing.active())
    }

    /// 顶层可见卡片窗是否已准备接管输入焦点。
    pub fn armed(&self) -> bool {
        self.top_visible().and_then(FloatWin::card).is_some_and(|c| c.typing.armed())
    }

    pub fn end_typing(&mut self) {
        for w in &mut self.windows {
            if let Some(c) = w.card_mut() {
                c.typing.end(); c.pictures.clear();
            }
        }
    }

    /// 这次 Ctrl+V 剪贴板里有图片 / 文件：下一趟 egui 键盘不要贴文字那份。
    pub fn drop_text_paste(&mut self) {
        if let Some(c) = self.top_visible_mut().and_then(FloatWin::card_mut) {
            c.typing.drop_text_paste();
        }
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

    fn top_visible(&self) -> Option<&FloatWin> {
        self.windows.iter().rev().find(|w| !w.minimized && !w.keeping)
    }

    fn top_visible_mut(&mut self) -> Option<&mut FloatWin> {
        self.windows.iter_mut().rev().find(|w| !w.minimized && !w.keeping)
    }

    fn bring_to_front(&mut self, idx: usize) {
        if idx + 1 < self.windows.len() {
            let w = self.windows.remove(idx);
            self.windows.push(w);
        }
        let top_id = self.windows.last().map(|w| w.id);
        for w in &mut self.windows {
            if Some(w.id) != top_id
                && let Some(c) = w.card_mut()
            {
                c.typing.end(); c.pictures.clear();
            }
        }
    }

    /// 指针按下时置顶命中的最顶层浮窗；点在所有浮窗之外时结束卡片打字焦点（不关普通浮窗），仅演示窗按蒙层关。
    fn press_at(&mut self, p: [f32; 2], area: Rect) -> bool {
        if let Some(idx) = self.windows.iter().rposition(|w| !w.minimized && !w.keeping && contains(w.panel_rect, p)) {
            self.bring_to_front(idx);
            return true;
        }
        self.end_typing();
        if !contains(area, p) {
            return false;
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

    /// 新开一个浮窗并放在最上面（同时结束旧卡片窗的打字焦点）。
    fn push(&mut self, content: Content) {
        self.end_typing();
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

    /// 在浮窗里打开一块白板（框实例）：还没保留的演示板走演示窗，别的开普通白板窗（已开同一块则置顶）。
    pub fn open_frame(&mut self, snap: &Snapshot, frame: Id) {
        if demo::is_board(snap, frame) {
            self.open_demo(Some(frame));
        } else if !self.raise(|w| matches!(w.content, Content::Board { frame: f } if f == frame)) {
            self.push(Content::Board { frame });
        }
    }

    /// 盖层页（闪卡复习、Alt+双击）里开的小窗：落在右边，不离开那一页。
    pub fn peek(&mut self, snap: &Snapshot, what: Peek) {
        match what {
            Peek::Source(node) | Peek::Card(node) => self.open_card(node, kb_domain::board::placed(snap, node).next().map(|i| i.id)),
            Peek::Board(node) => {
                let Some(inst) = kb_domain::board::placed(snap, node).next().map(|i| i.id) else { return };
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

    /// 在统一可编辑卡片浮窗中打开单张卡片（已开同一张则置顶并准备打字）。
    pub fn open_card(&mut self, node: Id, inst: Option<Id>) {
        let origin = inst.map_or(Origin::Note, Origin::Card);
        self.open_card_with(node, inst, origin, None);
    }

    /// 从收集盒 / 目录 / 日程 / 闪卡 / 搜索 / 聊天打开笔记（保留来源，已开同一张则置顶）。
    pub fn open_note(&mut self, node: Id, origin: Origin) {
        let inst = match origin {
            Origin::Card(i) => Some(i),
            _ => None,
        };
        self.open_card_with(node, inst, origin, None);
    }

    /// 打开一段导入对话并滑到第 turn 轮标题（截图 / 回跳用）。
    #[cfg(feature = "shots")]
    pub fn open_turn(&mut self, node: Id, origin: Origin, turn: u32) {
        let inst = match origin {
            Origin::Card(i) => Some(i),
            _ => None,
        };
        self.open_card_with(node, inst, origin, Some(turn));
    }

    fn open_card_with(&mut self, node: Id, inst: Option<Id>, origin: Origin, turn: Option<u32>) {
        if self.raise(|w| w.card().is_some_and(|c| c.node == node)) {
            if let Some(c) = self.windows.last_mut().and_then(FloatWin::card_mut) {
                if inst.is_some() {
                    c.inst = inst;
                }
                if turn.is_some() {
                    c.turn = turn;
                }
                c.typing.arm();
            }
            return;
        }
        self.push(Content::Card(Box::new(CardBody::new(node, inst, origin, turn))));
    }

    /// 截图用：第一扇窗放大到全屏、最后一扇最小化成右边的小条。
    #[cfg(feature = "shots")]
    pub fn shot_full_and_strip(&mut self) {
        let many = self.windows.len() > 1;
        if let (Some(first), true) = (self.windows.first_mut(), many) {
            first.fullscreen = true;
        }
        if let Some(last) = self.windows.last_mut() {
            last.minimized = true;
        }
    }

    /// 截图用：在顶层卡片窗中跳转到另一张关联卡。
    #[cfg(feature = "shots")]
    pub fn navigate_top(&mut self, target: Id, snap: &Snapshot) {
        if let Some(c) = self.top_visible_mut().and_then(FloatWin::card_mut) {
            c.navigate(target, snap);
        }
    }

    /// 截图用：翻转顶层卡片窗看背面关联。
    #[cfg(feature = "shots")]
    pub fn flip_top(&mut self) {
        if let Some(c) = self.top_visible_mut().and_then(FloatWin::card_mut) {
            c.flipped = !c.flipped;
            if c.flipped {
                c.typing.end(); c.pictures.clear();
                c.reset_tools();
            }
        }
    }

    /// 所有卡片浮窗（含刚关掉的）产生的写回 / 笔迹 / 插图请求。
    pub fn image_key(&mut self,delete:bool)->bool {
        self.top_visible_mut().and_then(FloatWin::card_mut).filter(|c|!c.flipped).is_some_and(|c|c.pictures.shortcut(delete,&mut c.out))
    }

    pub fn image_drop(&mut self)->Option<([f32;2],String)> {
        let (p,src)=self.top_visible_mut()?.card_mut()?.pictures.drop.take()?;
        (!self.windows.iter().any(|w|!w.minimized && contains(w.panel_rect,p)) && !self.on_tray(p)).then_some((p,src))
    }

    pub fn take_requests(&mut self) -> Vec<Request> {
        let mut out = std::mem::take(&mut self.written);
        for w in &mut self.windows {
            if let Some(c) = w.card_mut() {
                out.extend(c.take_requests());
            }
        }
        out
    }

    pub fn take_media(&mut self) -> Vec<(Arc<str>, Media)> {
        let mut out = Vec::new();
        for w in &mut self.windows {
            if let Some(c) = w.card_mut() {
                out.extend(c.typing.take_media());
            }
        }
        out
    }

    pub fn take_seeks(&mut self) -> Vec<(Arc<str>, f32)> {
        let mut out = Vec::new();
        for w in &mut self.windows {
            if let Some(c) = w.card_mut() {
                out.extend(c.typing.take_seeks());
            }
        }
        out
    }

    /// 把图片 / 音频 / 视频插进落点命中的卡片窗（或无落点时插进最顶层正面卡片窗）。命中并插入返回 true。
    pub fn insert(&mut self, files: Vec<PathBuf>, at: Option<[f32; 2]>) -> bool {
        let target = match at {
            Some(p) => self.windows.iter_mut().rev().find(|w| !w.minimized && !w.keeping && contains(w.panel_rect, p)),
            None => self.top_visible_mut(),
        };
        let Some(card) = target.and_then(FloatWin::card_mut).filter(|c| !c.flipped) else {
            return false;
        };
        card.insert(files, at);
        true
    }

    /// 切页时刷出全部未写回编辑（不关卡片窗）。
    pub fn flush(&mut self) -> Vec<Request> {
        let mut out = std::mem::take(&mut self.written);
        for w in &mut self.windows {
            if let Some(c) = w.card_mut() {
                out.extend(c.flush());
            }
        }
        out
    }

    /// 退出前刷出全部未写回编辑。
    pub fn quit(&mut self) -> Vec<Request> {
        let mut out = std::mem::take(&mut self.written);
        for w in &mut self.windows {
            if let Some(c) = w.card_mut() {
                out.extend(c.quit());
            }
        }
        out
    }

    pub fn rewrote(&mut self, node: Id, ok: bool) {
        for w in &mut self.windows {
            if let Some(c) = w.card_mut() {
                c.typing.rewrote(node, ok);
            }
        }
    }

    pub fn set_focused(&mut self, focused: bool) {
        if !focused {
            self.release_held();
        }
        for w in &mut self.windows {
            if let Some(c) = w.card_mut() {
                c.typing.set_focused(focused);
            }
        }
    }

    pub fn release_held(&mut self) {
        for w in &mut self.windows {
            w.clear_drags();
            if let Some(c) = w.card_mut() {
                c.release_held();
            }
        }
    }

    pub fn wake(&self, theme: &Theme, now: f64) -> Option<Duration> {
        self.windows.iter().filter_map(|w| w.card().and_then(|c| c.wake(theme, now))).min()
    }

    fn close_where(&mut self, pred: impl Fn(&FloatWin) -> bool) {
        if let Some(owner) = self.picker_owner
            && self.windows.iter().any(|w| w.id == owner && pred(w))
        {
            self.close_picker();
        }
        for w in self.windows.iter_mut().filter(|w| pred(w)) {
            if let Content::Card(card) = &mut w.content {
                self.written.extend(card.quit());
            }
        }
        self.windows.retain(|w| !pred(w));
    }

    fn close_id(&mut self, wid: u64) {
        self.close_where(|w| w.id == wid);
    }

    /// Esc：先收起选白板弹层 → 再收顶层卡片窗的画笔小纸 / 画笔工具 → 最后关最顶层未最小化的浮窗（关前自动落盘保存）。
    pub fn esc(&mut self) -> bool {
        if self.close_picker() {
            return true;
        }
        if let Some(top) = self.top_visible_mut()
            && let Some(card) = top.card_mut()
            && card.escape_inner()
        {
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
            match (&mut w.stage, &mut w.content) {
                (Some(stage), _) => body_board::wheel(stage, w.canvas_rect, pointer, delta_y, theme),
                (None, Content::Card(card)) => card.wheel(w.canvas_rect, delta_y, theme.ui.window.wheel),
                _ => {}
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

        // 1) 点击置顶：按下时命中最顶层的浮窗就提至最前；点窗外不关普通浮窗，仅结束打字焦点（演示窗点蒙层关）。
        if f.input.pressed
            && !self.picker.is_open()
            && let Some(p) = f.input.pointer
            && !self.on_tray(p)
        {
            self.press_at(p, f.area);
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
        let top_card_wid = self.top_visible().filter(|w| w.card().is_some()).map(|w| w.id);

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
            let wid = w.id;
            let active = active_wid == Some(wid);
            let top_card = top_card_wid == Some(wid);
            let def = place::default_size(w, f, &lim);
            place::drag(w, f, &lim, active, picker_open, def);
            let shown = place::animate(w, f, place::target(w, f, &lim, def));
            animating |= shown.animating;
            if w.keeping && !shown.rect_moving {
                finished_keeps.push(wid);
                continue;
            }
            let title = w.title(f.theme, f.snap, f.target);
            let bar = Bar::layout(ui, f, w, shown.panel, &lim, title);
            w.panel_rect = shown.panel;
            w.head_rect = bar.head;
            w.canvas_rect = bar.canvas;
            w.grip_rect = bar.grip;

            let is_demo = w.is_demo();
            let (fullscreen, moving, resizing, panning, head_rect) = (w.fullscreen, w.moving.is_some(), w.resizing.is_some(), w.panning.is_some(), w.head_rect);

            if matches!(w.content, Content::Card(_)) {
                let Content::Card(card) = &mut w.content else { unreachable!() };
                let (ready, busy, gone, ov) = card.prepare(ui, f, bar.canvas, bar.grip, active, top_card, picker_open, &mut self.card_prims);
                if gone {
                    finished_keeps.push(wid);
                    continue;
                }
                animating |= busy;
                let inside = match (ready, ov) {
                    (true, Some(ov)) => Inside::Card(&mut self.card_prims, card, ov),
                    _ => Inside::Empty,
                };
                chrome::draw(ui, f, wid, is_demo, fullscreen, moving, resizing, panning, head_rect, &bar, shown.panel, shown.veil, None, inside, false, &mut self.measure);
            } else {
                let drawn = body_board::draw(w, f, bar.canvas, bar.grip, active, picker_open);
                animating |= drawn.animating;
                let inside = drawn.frame.map_or(Inside::Empty, Inside::Board);
                chrome::draw(
                    ui,
                    f,
                    wid,
                    is_demo,
                    fullscreen,
                    moving,
                    resizing,
                    panning,
                    head_rect,
                    &bar,
                    shown.panel,
                    shown.veil,
                    Some(drawn.view),
                    inside,
                    picker_open && picker_owner == Some(wid),
                    &mut self.measure,
                );
            }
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
            let current_choice = target::choice(f.target, f.snap);
            self.picker.frame(ui, f.theme, f.dpr, f.win, f.input.pointer, f.snap, f.space_cfg, mode, &current_choice, None, f.main_board);
            animating |= self.picker.busy();
        }
        animating
    }

    /// 处理浮窗标题栏按钮、卡片内部按钮与选白板弹层事件。
    pub fn handle(&mut self, events: &[Event], snap: &Snapshot, theme: &Theme, sk: &mut Sketcher) -> Option<Action> {
        if self.windows.is_empty() {
            return None;
        }
        if let Some(choice) = self.picker.handle(events) {
            self.picker_owner = None;
            return Some(Action::Switch(choice));
        }

        let top_card_wid = self.top_visible().filter(|w| w.card().is_some()).map(|w| w.id);
        let mut close_wid = None;
        let mut restore_wid = None;
        let mut out_action = None;

        for w in &mut self.windows {
            let wid = w.id;
            if let Content::Card(card) = &mut w.content
                && let Some(act) = card.handle(events, wid, top_card_wid == Some(wid), theme, sk)
            {
                out_action = Some(match act {
                    CardAction::Jump(n) => Action::Jump(n),
                    CardAction::Connect(n) => Action::Connect(n),
                    CardAction::Chat(s) => Action::Chat(s),
                });
            }
        }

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
                    if let Some(c) = w.card_mut() {
                        c.typing.end(); c.pictures.clear();
                    }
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
                    out_action = Some(Action::KeepDemo(board_node));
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
        out_action
    }

    /// 键盘与输入法路由给最顶层可见卡片窗（打字时按 Esc 直接按分层收起或关窗）。
    pub fn keys(&mut self, ctx: &egui::Context, dpr: f32) -> (bool, Option<End>) {
        let Some(card) = self.top_visible_mut().and_then(FloatWin::card_mut).filter(|c| !c.flipped) else {
            return (false, None);
        };
        let (any, end) = card.keys(ctx, dpr);
        if matches!(end, Some(End::Esc)) {
            self.esc();
        }
        (any, end)
    }

    /// egui 通道：选白板弹层搜索框。
    pub fn field(&mut self, ctx: &egui::Context, theme: &Theme, dpr: f32) {
        if self.picker.is_open() {
            self.picker.field(ctx, theme, dpr);
        }
    }
}

#[cfg(test)]
mod tests {
    use kb_domain::{Id, Snapshot};
    use kb_ui::Event;

    use crate::sketch::Sketcher;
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
        let theme = kb_theme::load(&[]).unwrap();
        let mut sk = Sketcher::default();
        fw.open_frame(&snap, id(10));
        fw.open_card(id(20), None);
        let top_id = fw.windows[1].id;
        fw.handle(&[Event::Clicked(win_id(top_id, "min"))], &snap, &theme, &mut sk);
        assert!(fw.windows[1].minimized && fw.has_any());
        // Esc 跳过已最小化的，关掉可见的底层窗口；全最小化时不吞 Esc
        assert!(fw.esc());
        assert_eq!(fw.windows.len(), 1);
        assert!(!fw.has_any() && !fw.esc());
        fw.handle(&[Event::Clicked(bar_id(top_id))], &snap, &theme, &mut sk);
        assert!(!fw.windows[0].minimized);
    }

    #[test]
    fn fullscreen_toggle_and_close_by_click() {
        let mut fw = FloatWindows::default();
        let snap = Snapshot::default();
        let theme = kb_theme::load(&[]).unwrap();
        let mut sk = Sketcher::default();
        fw.open_frame(&snap, id(10));
        fw.open_card(id(20), None);
        let top_id = fw.windows[1].id;

        assert!(!fw.windows[1].fullscreen);
        fw.handle(&[Event::Clicked(win_id(top_id, "full"))], &snap, &theme, &mut sk);
        assert!(fw.windows[1].fullscreen);
        fw.handle(&[Event::Clicked(win_id(top_id, "full"))], &snap, &theme, &mut sk);
        assert!(!fw.windows[1].fullscreen);

        fw.handle(&[Event::Clicked(win_id(top_id, "close"))], &snap, &theme, &mut sk);
        assert_eq!(fw.windows.len(), 1);
        assert!(fw.windows.iter().all(|w| w.id != top_id));
    }

    const AREA: kb_scene::draw::Rect = [0.0, 0.0, 1000.0, 800.0];

    #[test]
    fn click_lower_window_brings_it_to_front_and_outside_keeps_card_open() {
        let mut fw = FloatWindows::default();
        let snap = Snapshot::default();
        fw.open_frame(&snap, id(10));
        fw.open_card(id(11), None);
        let first_id = fw.windows[0].id;
        fw.windows[0].panel_rect = [50.0, 50.0, 400.0, 350.0];
        fw.windows[1].panel_rect = [300.0, 50.0, 700.0, 350.0];

        // 点在只属于底层窗口 A 的区域 (100, 100) → A 置顶
        assert!(fw.press_at([100.0, 100.0], AREA));
        assert_eq!(fw.windows.last().unwrap().id, first_id);

        // 点在所有普通浮窗外 → 不关闭卡片窗与白板窗
        assert!(!fw.press_at([900.0, 700.0], AREA));
        assert_eq!(fw.windows.len(), 2);

        // 打开演示窗后，点在窗外蒙层区域 → 只关闭演示窗
        fw.open_demo(None);
        fw.windows.last_mut().unwrap().panel_rect = [200.0, 100.0, 900.0, 600.0];
        assert!(fw.windows.last().unwrap().is_demo());
        // 按在白板区外（聊天栏）：不算点外面，演示窗留着，好在聊天框里打字。
        assert!(!fw.press_at([10.0, 10.0], [100.0, 0.0, 1000.0, 800.0]));
        assert!(fw.windows.iter().any(|w| w.is_demo()));
        assert!(!fw.press_at([150.0, 650.0], AREA));
        assert!(!fw.windows.iter().any(|w| w.is_demo()));
        assert_eq!(fw.windows.len(), 2);
    }
}
