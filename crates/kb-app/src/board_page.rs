//! 白板页面：白板专属的状态（手势、编辑、拖动预览、工具条、位置栏、线按钮、提议、调色盘、手绘）和它的 `Page` 实现：
//! 输入路由（鼠标落在 kb-ui 哪一层登记过的地方就不给白板，命中表在 kb-ui hits.rs）、命令线程回复的去处、每帧的画法。
//! 点按和编辑在 canvas.rs，镜头和跳转在 nav.rs，各工具条的意图分发在 intents.rs。
//! 快捷键：F 聚焦选中的卡，P 播放（play_view.rs；播放开着时键盘只给它），回车打开选中的那一张（卡聚焦看；区域不走回车，点它的名字飞过去），Esc 按 nav.rs `escape` 的顺序退一步（盖层页开着时键盘只给那一页，见 overlays.rs），Ctrl+F 搜索，Ctrl+L 整理当前空间的布局，Ctrl+Z / Ctrl+Y 撤销重做，
//! Ctrl+V 粘贴图片或文件（命令线程读剪贴板，回来后和拖进来的文件同走 drop_in.rs）。

use std::{
    collections::{HashMap, HashSet},
    path::PathBuf,
    time::{Duration, Instant},
};

use kb_domain::Id;
use kb_scene::{Ui, skins::Sounds};
use kb_ui::{Cursor, Layer, UiState};
use winit::{
    event::{ElementState, MouseButton, MouseScrollDelta, TouchPhase, WindowEvent},
    keyboard::{Key, NamedKey},
};

use crate::{
    egui_layer::Ending,
    board_bar::{Bar, Tools},
    board_menu::BoardMenu,
    crumbs::Crumbs,
    edge_bar::EdgeBar,
    edge_tags::EdgeTags,
    edit::{self, Editing},
    focus_view::{self, FocusView},
    play_view::{self, PlayView},
    float_bar::{self, FloatBar},
    media_probe::Probe,
    views::Views,
    interact::Interact,
    layers::{self, COVER, INK, LINES, PLAY, Pass},
    name_edit, note_edit,
    sheet_edit,
    ops::{Reply, Request},
    overlays::{Effect, Overlays, PageIn},
    page::{Cx, Event, Opens, Page},
    page_keys::End,
    page_view::{self, Origin, PageView},
    player::Player,
    proposal_bar::ProposalBar,
    read_page::ReadPage,
    recall_page,
    transfer::Kind,
    search::Search,
    search_overlay,
    sketch::Sketcher,
    toolbar::{self, Toolbar},
    tray::Tray,
    image_pick::FilePick,
    spotlight::{Here, Spotlight},
};

pub struct BoardPage {
    /// 右上角的工具条：只画搜索框、聚焦、树状图的按钮，状态在下面三项。
    pub bar: Bar,
    /// 搜索框里的字和结果。
    pub search: Search,
    /// 聚焦的临时位置：按当前空间（`Self::here`）的坐标排，每帧按它取后台结果。
    pub spot: Spotlight,
    /// 左上角的位置栏。
    pub crumbs: Crumbs,
    /// 镜头返回栈（design/map.md 第 5 节）：跳转前压栈，位置栏「← 返回」或 Alt+Left 弹栈飞回。
    pub back: crate::nav::BackStack,
    /// 眼前在哪几层框里（从外往里，每帧按画出来的算，crumbs.rs `located`）：位置栏、聊天的"这块白板"、整理、播放认它。
    pub place: Vec<Id>,
    /// 建议关系线上的悬停按钮。
    pub edges: EdgeBar,
    /// R7 屏外关系的屏幕边缘去处签与多条展开菜单。
    pub edge_tags: EdgeTags,
    /// 提议按钮（和建议线的按钮同一层）。
    pub props: ProposalBar,
    /// 选中物上方的两级浮条（颜色、卡面……），也在建议线按钮那一层；预览它指着的选项也归它。
    pub float: FloatBar,
    /// 右键菜单（指针处，只放操作）。
    pub menu: BoardMenu,
    /// 浮条、右键菜单点出来的操作，这一帧末尾（intents）做：（操作，要改的实例，单选的那个）。
    pub todo: Vec<(crate::board_act::Act, Vec<Id>, Option<Id>)>,
    /// 白板上各层 kb-ui 共用的一份状态（一帧一个 Ui，含命中表）。
    pub ui: UiState,
    /// 白板底部的工具条和正在画的一笔。
    pub toolbar: Toolbar,
    pub sketch: Sketcher,
    /// 工具条的附件钮开着的选文件框（选完在 intents.rs 直接放上当前白板）。
    pub files: FilePick,
    /// 浮条「封面 → 选图」开着的单图选框及发起时选中的白板实例。
    pub cover_pick: (crate::image_pick::Pick<Option<PathBuf>>, Vec<Id>),
    /// 右键 / 中键拖动平移时上一个鼠标位置。
    pub pan: Option<[f64; 2]>,
    pub gesture: Interact,
    /// 上一帧指针换成了哪个手柄方向的形状（没指着手柄是 None）：变了才告诉窗口。
    /// 正在编辑的卡或线上的批注。
    pub editing: Option<Editing>,
    /// 切页 / 收口时来不及借 `Cx` 发出的编辑刷盘请求，下一帧开头或退出时发出。
    pending_edits: Vec<Request>,
    /// 触笔的压力 0–1；鼠标没有压力，固定为 1。
    pub pressure: f64,
    /// 这一批拖进来的文件：winit 一个文件来一个事件，攒到下一帧一起放（横向排开、一次撤销）。
    pub dropped: Vec<PathBuf>,
    /// 拖着悬在窗口上、还没松手的文件（winit `HoveredFile`，每个一个事件）：蒙层按它出（drop_overlay.rs）。
    hover: Vec<PathBuf>,
    /// 导航的＋点了（或 Ctrl+Alt+N）：这一帧末尾发"建一张收集盒草稿"，回来时沉浸打开它。
    pub new_paper: bool,
    /// 别的页面（个人页的聊天）点了白板上的卡 / 区域：外壳切回白板之后，下一帧（有 `Cx`）再去。
    goto: Option<Opens>,
    /// 沉浸编辑页开着时：打开前聊天面板收没收起（打开时收起、关上时还原；中途左下圆钮叫出来的照常用面板自己的开关）。
    zen_fold: Option<bool>,
    /// 录音的波形和时长（后台探测）、放声音的线程、白板录音卡波形横向拖拽跳转状态。
    pub probe: Probe,
    pub player: Player,
    pub scrub: Option<(std::sync::Arc<str>, kb_scene::draw::Rect, f32)>,
    /// 视图组件的行（后台出数，views.rs）。
    pub views: Views,
    /// 页面上的组件（快照换了才在后台解析，comps.rs）。
    comps: crate::comps::Comps,
    /// 双击 / 回车 / 右键"打开"的聚焦看（卡放大到中间，focus_view.rs）；它的"展开"再开下面的编辑页。
    pub focus: FocusView,
    /// 播放一块白板 / 一个框里的卡（play_view.rs）：右键菜单的"播放"或 P 键开；回车 / 双击中间那张开上面的聚焦看。
    pub play_view: PlayView,
    /// 沉浸编辑页（盖在白板上）。
    pub page: PageView,
    /// 盖在白板露出来的那块上的几页（闪卡、设置、主页、日程、收集盒、目录、阅读；表在 overlays.rs，同时只开一个）：开着时白板不收键盘。
    /// 收集盒页没开也数待整理几张（聊天面板的黄点）。
    pub overlays: Overlays,
    /// 导入进度与出错提示（收集盒与书架共用唯一一份状态，任一边点掉两边同步消失）。
    pub import: crate::transfer::Phase,
    /// 白板托盘（按 I / 点工具条的收集盒钮，tray.rs）：底部升起，拖卡上白板。
    pub tray: Tray,
    /// AI 演示的白板这边：开讲切镜头、跟随、讲完还原、「AI 改了 N 张」（ai_board.rs，画在 ai_board_view.rs）。
    pub ai: crate::ai_board::AiBoard,
    /// "让开"钮和"正在动"的实例（room_button.rs）。
    pub room: crate::room_button::RoomButton,
    ai_measure: crate::measure::Measure,
    /// AI 落卡、挪卡的动画（ai_motion.rs）：白板按它的偏移画；点步骤片重放也走它。
    pub ai_motion: crate::ai_motion::AiMotion,
    /// 通用浮动小窗管理器（float_window.rs）：多小窗、拖动移动、缩放、最小化条、全屏切换、单张卡片对照、演示窗与读书白板。
    pub float_windows: crate::float_window::FloatWindows,
    /// 阅读分屏下右侧主白板左上角的统一可搜索白板切换器（切回主白板后也能再切别的白板或本书弹窗）。
    pub read_board_picker: crate::board_picker::BoardPicker,
    read_switch_rect: kb_scene::draw::Rect,
    /// 工具条「传送门」钮打开的目的地选择器（复用 `board_picker.rs`）和已选中的目的地 id。
    pub portal_picker: crate::board_picker::BoardPicker,
    pub portal_target: Option<Id>,
    /// 各张地图持久化的镜头与排序缓存（`map_state` 表，键为 `"main"` 或独立地图框实例 id）。
    pub map_views: HashMap<String, kb_domain::MapView>,
    pub map_ord: HashMap<String, i64>,
    maps_loaded: bool,
    /// 点位置栏下拉「＋ 新地图」发出的 `ActTagged` 标签，以及建好后待切过去的地图框实例 id。
    pub new_map_tag: Option<u64>,
    pub pending_map: Option<Id>,
    /// 盖层页的来源栈：从哪一页切到这一页（Esc 退到头回它，没有就回白板；escape.rs）。
    pub(crate) came_from: Vec<Opens>,
    /// 这一次是"回上一页"或导航条并列切页，不把当前页记成来源（escape.rs）。
    pub(crate) skip_from: bool,
}

impl BoardPage {
    /// 撤销 / 重做（快捷键、工具条、盖层页都走这里）：可能让一块区域又压回兄弟（比如撤掉"让开"），落地后让"让开"钮重新判一遍。
    pub(crate) fn undo(&mut self, snap: &kb_domain::Snapshot, out: &mut crate::page::Outbox, r: Request) {
        self.room.arm_all(snap);
        out.send(r);
    }

    pub fn new(read: ReadPage) -> Self {
        BoardPage {
            bar: Bar::default(),
            search: Search::default(),
            spot: Spotlight::default(),
            crumbs: Crumbs::default(),
            back: crate::nav::BackStack::default(),
            place: Vec::new(),
            edges: EdgeBar::default(),
            edge_tags: EdgeTags::default(),
            props: ProposalBar::default(),
            float: FloatBar::default(),
            menu: BoardMenu::default(),
            todo: Vec::new(),
            ui: UiState::default(),
            goto: None,
            toolbar: Toolbar::default(),
            files: FilePick::default(),
            cover_pick: Default::default(),
            sketch: Sketcher::default(),
            pan: None,
            gesture: Interact::new(),
            room: Default::default(),
            editing: None,
            pending_edits: Vec::new(),
            pressure: 1.0,
            dropped: Vec::new(),
            hover: Vec::new(),
            new_paper: false,
            zen_fold: None,
            probe: Probe::default(),
            player: Player::default(),
            scrub: None,
            views: Views::default(),
            comps: Default::default(),
            focus: FocusView::default(),
            play_view: PlayView::default(),
            page: PageView::default(),
            overlays: Overlays::new(read),
            import: crate::transfer::Phase::Idle,
            tray: Tray::default(),
            ai: Default::default(),
            ai_motion: Default::default(),
            ai_measure: Default::default(),
            float_windows: Default::default(),
            read_board_picker: crate::board_picker::BoardPicker::new("read_side_board_picker"),
            read_switch_rect: [0.0; 4],
            portal_picker: crate::board_picker::BoardPicker::new("portal_board_picker"),
            portal_target: None,
            map_views: HashMap::new(),
            map_ord: HashMap::new(),
            maps_loaded: false,
            new_map_tag: None,
            pending_map: None,
            came_from: Vec::new(),
            skip_from: false,
        }
    }

    /// 白板的当前空间（`Camera::here`，唯一来源）和 `[space]` 设置：聚焦的临时位置按它的坐标排（spotlight.rs）。
    pub fn here(cx: &Cx) -> Here {
        (cx.live.as_ref().and_then(|l| l.stage.camera.here()), cx.space)
    }

    /// 没发的写入：卡内编辑（收口成请求）、日程框、编辑页和聚焦看没写回的字。
    pub(crate) fn flush(&mut self, theme: &kb_theme::Theme, snap: &kb_domain::Snapshot) -> Vec<Request> {
        let mut out = std::mem::take(&mut self.pending_edits);
        if let Some(e) = self.editing.take() {
            out.extend(e.into_requests(theme, snap));
        }
        out.extend(self.overlays.plan.flush_edit());
        out.append(&mut self.page.flush());
        out.append(&mut self.focus.flush());
        out
    }

    /// 有盖层页盖着白板。
    pub fn covers(&mut self) -> bool {
        self.overlays.top().is_some()
    }

    /// 悬着的文件松手会进收集盒时有几个（蒙层要出）；沉浸编辑页开着时它们插进纸里，不出。covered：有盖层页盖着白板。
    fn hover_imports(&self, covered: bool) -> Option<usize> {
        (!self.page.zen() && !self.hover.is_empty() && crate::drop_in::imports(&self.hover, covered)).then_some(self.hover.len())
    }

    /// 命令线程发来的设置（开机、设置页改完）：设置页显示它，白板的笔换成默认笔和颜色。
    fn look(&mut self, s: &crate::settings::Settings) {
        self.overlays.settings.set_look(&s.look);
        self.sketch.brush.clone_from(&s.look.pen.brush);
        self.sketch.color = s.look.pen.color();
        self.overlays.recall.reveal = recall_page::Reveal::named(&s.look.reveal);
    }

    /// 白板露出来的那块（layers.rs `board_area`：导航条下面、聊天面板右边），屏幕物理像素 [x0, y0, x1, y1]：飞相机按它取景。窗口建好之前是空的。
    pub fn board_area(&self, cx: &Cx) -> [f64; 4] {
        let Some(l) = cx.live.as_ref() else { return [0.0; 4] };
        let v = &l.stage.view;
        layers::board_area(cx.theme, cx.chat.side(cx.theme), [v.size[0] as f32, v.size[1] as f32], v.dpr as f32).map(f64::from)
    }

    /// 阅读页右边的白板对到这张卡：镜头跳过去（不留选中），一半时再挪到右半边的中间。
    fn show_beside(&mut self, cx: &mut Cx, node: Id) {
        self.jump(cx, node);
        self.gesture.selected.clear();
        let shift = self.overlays.read.half().then(|| f64::from(cx.theme.ui.read.split) / 2.0);
        if let (Some(l), Some(k)) = (cx.live.as_deref_mut(), shift) {
            l.stage.view.pan[0] += l.stage.view.size[0] * k;
        }
    }

    /// 输入路由：返回要不要再画一帧。
    fn input(&mut self, cx: &mut Cx, event: &WindowEvent, consumed: bool) -> bool {
        let Some(l) = cx.live.as_deref_mut() else { return false };
        // 鼠标落在 kb-ui 某一层登记过的地方（上一帧的命中表）：按下、滚轮、触笔都不给白板。
        let on_ui = l.cursor.is_some_and(|p| self.ui.top([p[0] as f32, p[1] as f32]) != Layer::BASE);
        let theme = cx.theme;
        // 白板上的任何输入（滚轮、点、键盘；聊天栏打字不算）停跟 AI 演示这一轮剩下的部分（design/ai-demo.md「镜头跟随」）。
        let typing_chat = l.egui.ctx().egui_wants_keyboard_input();
        match event {
            WindowEvent::MouseWheel { .. } | WindowEvent::MouseInput { state: ElementState::Pressed, .. } if !consumed && !on_ui => self.ai.stop(),
            WindowEvent::KeyboardInput { .. } if !typing_chat => self.ai.stop(),
            _ => {}
        }
        match event {
            // Esc 不在这里处理：记进 kb-ui 的输入，画那一帧时由部件先用、没人用才轮到 `escape`（escape.rs）。
            WindowEvent::KeyboardInput { event, .. } if event.state == ElementState::Pressed && event.logical_key == Key::Named(NamedKey::Escape) && !typing_chat && !self.wants_text_input() => return true,
            WindowEvent::Focused(false) => {
                self.pan = None;
                self.gesture.cancel();
                self.sketch.live = None;
                return true;
            }
            // 搜索浮层开着时独占全部键盘输入（即使搜索框失焦也不穿透 Delete / N / F / Ctrl+Z / Esc 到底层盖层页或白板）。
            WindowEvent::KeyboardInput { .. } if self.search.open => return true,
            // 盖层页开着（沉浸编辑页没盖在它上面）：键盘只给最上面那页，白板的快捷键一个都不管；Esc 在页里退一步，能撤的页留着撤销 / 重做。
            WindowEvent::KeyboardInput { event, .. } if !self.page.zen() && self.covers() => {
                if event.state == ElementState::Pressed && !l.egui.ctx().egui_wants_keyboard_input()
                    && let Some(o) = self.overlays.top()
                {
                    match &event.logical_key {
                        Key::Character(c) if l.ctrl && matches!(c.to_ascii_lowercase().as_str(), "f" | "k") => {
                            self.search.show(self.overlays.recall.open);
                        }
                        Key::Character(c) if l.ctrl && !l.shift && c.eq_ignore_ascii_case("z") && o.undo_own() => {}
                        Key::Character(c) if o.undo() => {
                            if let Some(r) = undo_key(c, l.ctrl, l.shift) {
                                cx.out.send(r);
                            }
                        }
                        _ => {}
                    }
                }
            }
            // 播放开着（上面没开聚焦看、编辑页）：键盘只给播放——左右换卡、Home / End 到头、回车开中间那张、↑ 退出子框、Esc 退一步；白板的快捷键一个都不管。
            WindowEvent::KeyboardInput { event, .. } if event.state == ElementState::Pressed && self.play_view.active() && !self.focus.active() && !self.page.zen() => {
                match &event.logical_key {
                    Key::Named(NamedKey::ArrowLeft) => self.play_view.step(-1),
                    Key::Named(NamedKey::ArrowRight) => self.play_view.step(1),
                    Key::Named(NamedKey::Home) => self.play_view.step(i32::MIN),
                    Key::Named(NamedKey::End) => self.play_view.step(i32::MAX),
                    Key::Named(NamedKey::ArrowUp) => _ = self.play_view.up(),
                    Key::Named(NamedKey::Enter) => self.play_view.open_current(cx.snap, theme),
                    _ => return false,
                }
            }
            // 沉浸编辑页上 Ctrl+V（仅当聊天框等 egui 输入框未持焦时）：字由 egui 贴（page_keys.rs），剪贴板里的图片、文件交命令线程读，回来插进这张纸（drop_in.rs）。
            WindowEvent::KeyboardInput { event, .. }
                if self.page.zen() && !l.egui.ctx().egui_wants_keyboard_input() && event.state == ElementState::Pressed && l.ctrl && !l.shift && matches!(&event.logical_key, Key::Character(c) if c.eq_ignore_ascii_case("v")) =>
            {
                // 按下时读一次剪贴板：有图片 / 文件就只贴它们，egui 同时给的文字那份丢掉（page_typing.rs `keys`）。
                if crate::paste::holds_media() {
                    self.page.drop_text_paste();
                    cx.out.send(Request::Paste);
                }
            }
            // 正在页上打字：键盘全归编辑页（egui 那一趟交给 page_keys.rs），白板的快捷键一个都不管。
            WindowEvent::KeyboardInput { event, .. } if event.state == ElementState::Pressed && !l.egui.ctx().egui_wants_keyboard_input() && !self.page.typing() && !self.focus.typing() => {
                // 沉浸编辑页、聚焦看开着：白板退下了（或盖着罩子），它的快捷键不管。
                let zen = self.page.zen() || self.focus.active();
                // Delete / Backspace：删选中的卡和区域（浮条"⋯ › 删除"同一件事）。编辑、聚焦时不删。
                if matches!(event.logical_key, Key::Named(NamedKey::Delete | NamedKey::Backspace)) {
                    if !zen && self.editing.is_none() && !self.spot.active() {
                        self.delete_selected(cx);
                    }
                    return false;
                }
                if event.logical_key == Key::Named(NamedKey::Enter) {
                    if !zen && self.editing.is_none() {
                        self.open_selected(cx);
                    }
                    return false;
                }
                if l.alt && !l.ctrl && event.logical_key == Key::Named(NamedKey::ArrowLeft) {
                    if !zen && self.editing.is_none() {
                        self.go_back(cx);
                    }
                    return false;
                }
                let Key::Character(c) = &event.logical_key else { return false };
                if let Some(r) = undo_key(c, l.ctrl, l.shift) {
                    self.undo(cx.snap, cx.out, r);
                    return true;
                }
                match (c.to_ascii_lowercase().as_str(), l.ctrl, l.shift) {
                    ("n", true, _) if l.alt => self.new_paper = true,
                    _ if zen => return false,
                    ("f" | "k", true, _) => self.search.show(self.overlays.recall.open),
                    ("l", true, _) => self.arrange(cx),
                    ("v", true, _) => _ = cx.out.send(Request::Paste),
                    ("f", false, _) => self.toggle_focus(cx),
                    ("n", false, _) if !l.alt => self.new_card(cx),
                    ("i", false, _) => self.tray.toggle(),
                    ("p", false, _) => self.play_selected(cx),
                    ("-", false, _) => self.zoom_key(cx, -1.0),
                    ("=" | "+", false, _) => self.zoom_key(cx, 1.0),
                    _ => return false,
                }
            }
            WindowEvent::CursorMoved { position, .. } => {
                let p = [position.x, position.y];
                if let Some(prev) = self.pan {
                    l.stage.camera.cancel();
                    l.stage.view.pan = [l.stage.view.pan[0] + p[0] - prev[0], l.stage.view.pan[1] + p[1] - prev[1]];
                    self.pan = Some(p);
                }
                l.cursor = Some(p);
                // 正在横向拖动白板录音卡波形条：持续跳转播放进度，不触发画布拖动。
                if let Some((src, rect, secs)) = self.scrub.clone()
                    && let Some(root) = l.surface.root.as_deref()
                {
                    let frac = ((p[0] as f32 - rect[0]) / (rect[2] - rect[0]).max(1.0)).clamp(0.0, 1.0);
                    self.player.seek_file(root, &src, frac, secs);
                    l.window.request_redraw();
                    return true;
                }
                // 左键拖空白处 = 平移（ui-redesign.md「白板编辑规矩」多选）；Shift 拖才是框选。
                if let Some(d) = self.gesture.moved(p, crate::interact::Mods { shift: l.shift, alt: l.alt }, &l.stage.board, &l.stage.view) {
                    l.stage.camera.cancel();
                    l.stage.view.pan = [l.stage.view.pan[0] + d[0], l.stage.view.pan[1] + d[1]];
                }
                self.sketch.moved(p, self.pressure, &l.stage.view, &l.stage.board, theme);
            }
            // 触笔：带压力的话记下来；手绘工具开着时按下、移动、抬起当作左键。
            WindowEvent::Touch(t) if self.sketch.active() && !on_ui => {
                let p = [t.location.x, t.location.y];
                self.pressure = t.force.map_or(1.0, |f| f.normalized());
                l.cursor = Some(p);
                match t.phase {
                    TouchPhase::Started => self.press(cx),
                    TouchPhase::Moved => self.sketch.moved(p, self.pressure, &l.stage.view, &l.stage.board, theme),
                    _ => self.release(cx),
                }
            }
            WindowEvent::MouseInput { state, button, .. } => {
                if *button == MouseButton::Left && *state == ElementState::Pressed && self.crumbs.menu_open() {
                    if let Some(p) = l.cursor {
                        self.crumbs.eat([p[0] as f32, p[1] as f32]);
                    }
                }
                let over_input = l.egui.ctx().is_pointer_over_egui();
                match (button, state) {
                    (MouseButton::Left, ElementState::Pressed) if !consumed && !over_input && !on_ui => {
                        // 点到输入框外面：先保存当前编辑，再照常处理这一下点击；按在正编辑的这张卡自己身上（边、空隙）不收口：
                        // 收口会把还空着的新卡删掉，接着的拖动就拖在一张没了的卡上。编辑跟着卡走，不打断打字。
                        if !self.on_editing_card(l) {
                            self.finish_edit(cx);
                        }
                        self.press(cx);
                    }
                    (MouseButton::Left, ElementState::Released) => self.release(cx),
                    // 右键：在指针处出菜单（只放操作）；点在没东西的地方就收起。
                    (MouseButton::Right, ElementState::Pressed) if !consumed && !over_input && !on_ui => self.context_menu(cx),
                    // 中键拖也平移。
                    (MouseButton::Middle, s) => self.pan = if *s == ElementState::Pressed { l.cursor } else { None },
                    _ => return false,
                }
            }
            WindowEvent::HoveredFile(path) => self.hover.push(path.clone()),
            WindowEvent::HoveredFileCancelled => self.hover.clear(),
            WindowEvent::DroppedFile(path) => {
                self.hover.clear();
                self.dropped.push(path.clone());
            }
            // 选白板的弹层或地图下拉开着：滚轮只归它（kb-ui 那份输入照样收得到），白板不跟着缩放。
            WindowEvent::MouseWheel { .. } if self.popup_open() => {}
            WindowEvent::MouseWheel { delta, .. }
                if self.float_windows.has_visible() && l.cursor.is_some_and(|at| self.float_windows.wants_wheel(at)) =>
            {
                let notches = match delta {
                    MouseScrollDelta::LineDelta(_, y) => *y as f64,
                    MouseScrollDelta::PixelDelta(p) => p.y / 120.0,
                };
                if let Some(at) = l.cursor
                    && self.float_windows.wheel(at, notches, theme)
                {
                    return true;
                }
                return consumed;
            }
            // 打字的卡上滚轮：egui 的输入框把滚轮当成自己的（consumed），白板照样缩放；卡里的字不靠滚轮翻（卡随字长高）。
            WindowEvent::MouseWheel { delta, .. } if (!consumed || self.on_editing_card(l)) && !on_ui => {
                let notches = match delta {
                    MouseScrollDelta::LineDelta(_, y) => *y as f64,
                    MouseScrollDelta::PixelDelta(p) => p.y / 120.0,
                };
                let v = &theme.view;
                let at = l.cursor.unwrap_or([l.stage.view.size[0] / 2.0, l.stage.view.size[1] / 2.0]);
                l.stage.camera.zoom_by(&mut l.stage.view, at, (notches * v.wheel).exp(), [v.zoom_min, v.zoom_max], theme.spring("zoom"));
            }
            // 聚焦看 / 编辑页走 page_keys.rs 直接读 egui 原始事件，egui 的 consumed 为 false，键盘和输入法必须立刻重画，否则打字要等光标闪烁定时器才上屏。
            WindowEvent::KeyboardInput { .. } | WindowEvent::Ime(_) => {}
            _ => return consumed,
        }
        true
    }

    /// 指针此刻是不是按在正编辑的那张卡上（卡的矩形来自上一帧的命中表）。
    fn on_editing_card(&self, l: &crate::window::Live) -> bool {
        let Some(p) = l.cursor else { return false };
        l.stage.board.index().top(p.map(|v| v as f32)).is_some_and(|top| self.editing.as_ref().is_some_and(|e| e.is_card(top)))
    }

    /// 盖层页交回的事（overlays.rs `Effect`）：只在这里路由；要去哪里交给外壳 `route`（导航跟着亮）。
    pub(crate) fn apply(&mut self, cx: &mut Cx, e: Effect) {
        match e {
            Effect::Send(r) => _ = cx.out.send(r),
            Effect::Open(node, from) => {
                self.finish_edit(cx);
                for o in self.overlays.all() {
                    if o.is_open() {
                        o.blur();
                    }
                }
                self.page.open(node, from);
            }
            Effect::Go(to) => cx.open = Some(to),
            Effect::Back => self.back_page(cx),
            Effect::OpenBookBoard { title, region } => {
                if self.float_windows.has_read_open() {
                    self.float_windows.close_read();
                } else {
                    self.float_windows.open_book_board(title, region);
                }
            }
            Effect::PanBoard(space) => {
                let half = self.overlays.read.half();
                let area = self.board_area(cx);
                let Some(l) = cx.live.as_deref_mut() else { return };
                let view_size = l.stage.view.size;
                let (side, target_area) = if half {
                    let s = view_size[0] * f64::from(cx.theme.ui.read.split);
                    (s, [s, 0.0, view_size[0], view_size[1]])
                } else {
                    (area[0], area)
                };
                match space {
                    kb_domain::board::Space::Root(region) => {
                        crate::nav::fit_region(&mut l.stage, cx.snap, cx.theme, cx.space.geometry, region, side);
                    }
                    kb_domain::board::Space::Frame { frame, .. } => {
                        let now = l.start.elapsed().as_secs_f64();
                        let s = &mut l.stage;
                        if let Some(c) = s.board.drawn() {
                            s.camera.open(frame, cx.theme.ai_demo.fill as f64, target_area, &mut s.view, c, now, cx.theme);
                        }
                    }
                }
                self.gesture.selected_edge = None;
                self.gesture.selected.clear();
                l.window.request_redraw();
            }
            Effect::Page(view, nav) => self.views.step(view, nav),
            Effect::Light(view, goal) => self.views.set_focus(view, goal),
            Effect::Cell(comp, row, col) => self.editing = sheet_edit::SheetEdit::open(cx.snap, comp, row, col).map(Editing::Sheet),
            Effect::ClearImport => self.import = crate::transfer::Phase::Idle,
            Effect::ShowImported(cards) => {
                self.overlays.list.reveal(cards);
                cx.open = Some(Opens::List(None));
            }
            Effect::Gather(ids, bring, to) => {
                let steps = crate::board_steps::gather_steps(cx.snap, cx.cmd, &ids, &bring, to);
                if !steps.is_empty() {
                    cx.out.send(Request::Act("batch", serde_json::json!({ "commands": steps })));
                }
            }
        }
    }

    /// 白板自己的指针（别处的控件各报各的，kb-ui cursor.rs）：(正拖着时的样子, 只是指着时的样子)。
    fn board_cursor(&self, l: &crate::window::Live, grab: Option<crate::interact::Grab>, theme: &kb_theme::Theme) -> (Option<Cursor>, Cursor) {
        let handle = self.gesture.handle(grab, l.cursor, &theme.edit, l.stage.view.dpr as f32).map(|h| match h {
            [-1, -1] | [1, 1] => Cursor::ResizeNwSe,
            [1, -1] | [-1, 1] => Cursor::ResizeNeSw,
            [_, 0] => Cursor::ResizeEw,
            _ => Cursor::ResizeNs,
        });
        // 正拖着手柄时保持那个方向的双箭头，不换成握拳。
        let held = self.gesture.held_cursor().map(|c| handle.unwrap_or(c));
        let hover = handle.or_else(|| {
            let p = l.cursor?.map(|v| v as f32);
            let (board, hits) = (l.stage.board.index(), l.stage.board.hits());
            if hits.play_at(p).is_some() || hits.wave_at(p).is_some() || hits.link_at(p).is_some() {
                return Some(Cursor::Hand);
            }
            // 拿着卡片 / 文字工具或指着卡片连接点：十字，提示可点按放置 / 拉线。
            if self.sketch.tool.places() || hits.anchor_at(p).is_some() {
                return Some(Cursor::Cross);
            }
            // 区域名点了飞过去：手形。名字画在卡上面（点中的顺序同 interact.rs），所以先问它。
            if board.name_at(p).is_some() {
                return Some(Cursor::Hand);
            }
            if board.top(p).is_some() {
                return None;
            }
            // 日历、时间线：能点的窗口名是手，画面空处能拖着翻页是张开的手。
            if matches!(hits.hit_at(p), Some(kb_scene::components::Hit::Nav(..))) {
                return Some(Cursor::Hand);
            }
            if hits.pager_at(p).is_some() {
                return Some(Cursor::Grab);
            }
            // 线上的把手能拖（张开的手），线本身点了选中（手）。
            if hits.edges.handle_at(p).is_some() { Some(Cursor::Grab) } else { hits.edges.near(p).map(|_| Cursor::Hand) }
        });
        (held, hover.unwrap_or_default())
    }

    /// 键盘 - / +：以窗口中心缩放一下（`[view] key`），和滚轮共用上下限与平滑弹簧。
    fn zoom_key(&mut self, cx: &mut Cx, dir: f64) {
        let Some(l) = cx.live.as_deref_mut() else { return };
        let v = &cx.theme.view;
        let at = [l.stage.view.size[0] / 2.0, l.stage.view.size[1] / 2.0];
        l.stage.camera.zoom_by(&mut l.stage.view, at, (dir * v.key).exp(), [v.zoom_min, v.zoom_max], cx.theme.spring("zoom"));
    }

    /// 命令线程的回复。预览偏移（settle）留到白板真画上新快照为止，在 frame 里清（缓存在后台重建，晚几帧）。
    fn reply(&mut self, cx: &mut Cx, reply: Reply) {
        match reply {
            Reply::Created(Some(inst)) => {
                self.start_edit(cx, inst);
                if let Some(Editing::Card(e)) = self.editing.as_mut() {
                    e.created = true;
                }
            }
            Reply::Framed(Some(inst)) => self.start_rename(cx, inst),
            Reply::Pasted(files) => self.drop_files(cx, files, false),
            Reply::Dropped { found, unread } => {
                if let Some(inst) = found {
                    self.jump_instance(cx, inst);
                }
                if unread > 0 {
                    cx.nav.notice.show(format!("{unread} 个文件读不了"), false);
                }
            }
            Reply::Opened { settings, .. } => {
                // 自动链接的门槛给白板的后台缓存：卡面、编辑页、聚焦看的关键词和反链都从那份来。
                if let Some(live) = cx.live.as_mut() {
                    live.stage.board.set_link(settings.link.rule);
                }
                self.sketch.pen = settings.pen.clone();
                cx.chat.width = settings.look.chat_width;
                self.look(&settings);
            }
            Reply::Look(settings) => self.look(&settings),
            // 清点被取消后才到的结果不算数：只有还显示着"清点中"才接"等确认"。
            Reply::Transfer(Kind::Import, phase) => {
                if !matches!(phase, crate::transfer::Phase::Confirm(_)) || self.import == crate::transfer::Phase::Scanning {
                    self.import = phase;
                }
            }
            Reply::Transfer(Kind::Export, phase) => self.overlays.settings.export.phase = phase,
            Reply::Found(q, hits, chats) => {
                let here = cx.live.as_deref().and_then(|l| l.stage.camera.here());
                self.search.found(q, hits, chats, cx.snap, cx.theme, here);
            }
            Reply::MapViews(list) => {
                for mv in list {
                    self.map_ord.insert(mv.map.clone(), mv.ord);
                    self.map_views.insert(mv.map.clone(), mv);
                }
            }
            Reply::Read(name, v, tag) => {
                if name == "map" && self.new_map_tag == Some(tag) {
                    self.new_map_tag = None;
                    if let Some(fid) = v["frame"].as_str().and_then(|s| s.parse::<Id>().ok()) {
                        self.pending_map = Some(fid);
                    }
                }
                for o in self.overlays.all() {
                    o.reply(name, &v, tag);
                }
            }
            // 调色盘跳过了手写的、解析不了的覆盖：一句安静的状态告诉用户这几张没改。
            Reply::Restyled { skipped } if skipped > 0 => cx.nav.notice.show(format!("{skipped} 张卡的样式是手写的，没有改"), false),
            Reply::Rewrote { node, ok } => {
                self.page.rewrote(node, ok);
                self.focus.rewrote(node, ok);
            }
            Reply::Drafted(Some(node)) => {
                self.page.open(node, Origin::Inbox);
                self.page.created();
            }
            Reply::Sessions(..) | Reply::Proposals(_) | Reply::Turn { .. } | Reply::Ai(_) | Reply::Canvas { .. } | Reply::Component { .. } | Reply::AiChanged(_) | Reply::Failed(_) => unreachable!("聊天的回复和失败的话外壳已经收走（window.rs `reply`）"),
            Reply::Restyled { .. } | Reply::Created(None) | Reply::Framed(None) | Reply::Drafted(None) | Reply::Done | Reply::Stats { .. } => {}
        }
    }
}

impl Page for BoardPage {
    fn event(&mut self, cx: &mut Cx, e: Event) -> bool {
        match e {
            Event::Window(event, consumed) => return self.input(cx, event, consumed),
            // 聚焦结果按新主题 / 新快照重算。
            Event::Theme | Event::Snap => {
                let h = Self::here(cx);
                self.spot.refresh(cx.snap, cx.theme, h);
            }
            Event::Reply(r) => self.reply(cx, r),
        }
        true
    }

    fn wants_board(&self) -> bool {
        true
    }

    fn wants_text_input(&self) -> bool {
        !self.search.open && (self.page.typing() || self.focus.typing() || self.page.armed() || self.focus.armed())
    }

    /// 切去别的页面：卡内编辑、没发的写入现在交出去（页面离开后不再画帧，自动保存不会再触发）。
    /// 只交写入，不关页：沉浸编辑页、聚焦看回来还开着（关窗口才走 `quit`）。
    fn leave(&mut self, cx: &mut Cx) {
        for r in self.flush(cx.theme, cx.snap) {
            cx.out.send(r);
        }
    }

    /// 关窗口：先交出写入，再把编辑页、聚焦看的空白新纸收尾。
    fn quit(&mut self, theme: &kb_theme::Theme, snap: &kb_domain::Snapshot) -> Vec<Request> {
        let mut out = self.flush(theme, snap);
        out.append(&mut self.page.quit());
        out.append(&mut self.focus.quit());
        out
    }

    /// 搜索叫出整窗搜索浮层；盖层页盖住白板露出来的那块（同时只开一个）；＋ 开一张沉浸空白纸。
    /// 切到白板页面（导航上别的行）收起盖层页、沉浸编辑页、搜索框并刷盘收口原地编辑。
    fn open(&mut self, what: Opens, theme: &kb_theme::Theme, snap: &kb_domain::Snapshot) -> bool {
        // 盖在白板上的几页同时只开一个：去哪一页（或回白板）先把别的都收起，搜索、＋只是动作，不动它们。
        if what.is_place() {
            self.note_from(what);
            if let Some(e) = self.editing.take() {
                self.pending_edits.extend(e.into_requests(theme, snap));
            }
            self.search.close();
            self.page.close();
            self.menu.close();
            self.toolbar.dismiss();
            self.drop_targets();
            self.focus.close();
            self.play_view.close();
            for o in self.overlays.all() {
                o.close();
            }
        }
        let o = &mut self.overlays;
        match what {
            Opens::Page(_) => {}
            Opens::Home => o.home.show_home(),
            Opens::Plan => o.plan.show(),
            Opens::Cards => o.recall.show(),
            Opens::Study(deck) => {
                o.recall.seed(&o.home.material.decks);
                o.recall.show();
                o.recall.study(Some(deck));
            }
            Opens::Settings => o.settings.show(),
            Opens::Inbox => o.inbox.show(),
            Opens::Read => o.read.show(),
            Opens::List(at) => o.list.show(snap, at),
            Opens::Search => self.search.show(self.overlays.recall.open),
            Opens::New => self.new_paper = true,
            // 要快照的几样留到下一帧开头做（那时有 `Cx`；在画之前，不闪一帧）。
            Opens::Jump(_) | Opens::JumpInst(_) | Opens::Focus(_) | Opens::Book(_) | Opens::Demo(_) => self.goto = Some(what),
        }
        if !self.covers() {
            self.came_from.clear();
        }
        true
    }

    fn frame(&mut self, cx: &mut Cx) {
        if !self.maps_loaded {
            self.maps_loaded = true;
            cx.out.send(Request::MapViews);
        }
        if let Some(fid) = self.pending_map
            && cx.snap.instance(fid).is_some()
            && cx.live.as_deref().is_some_and(|l| l.stage.board.drawn().is_some_and(|c| c.spaces.at.contains_key(&fid)))
        {
            self.pending_map = None;
            self.switch_map(cx, Some(fid));
        }
        for req in self.pending_edits.drain(..) {
            cx.out.send(req);
        }
        if let Some(goto) = self.goto.take() {
            // 盖层页开着时白板不画、也不重建缓存：刚在目录里搬过卡就"在白板上看"，缓存还是旧位置。等它追上快照再跳。
            let stale = cx.live.as_deref().is_some_and(|l| l.stage.board.rev().is_some_and(|r| r < cx.snap.rev));
            match goto {
                Opens::Jump(_) | Opens::JumpInst(_) if stale => self.goto = Some(goto),
                Opens::Jump(node) => self.jump(cx, node),
                Opens::JumpInst(inst) => self.jump_to_inst(cx, inst),
                Opens::Focus(region) => self.focus_region(cx, region),
                Opens::Book(book) => self.overlays.read.open_book(cx.snap, book),
                Opens::Demo(frame) => {
                    if cx.snap.instance(frame).is_some_and(|i| kb_domain::board::on_map(cx.snap, i)) {
                        self.fit(cx, frame);
                    } else if crate::float_window::is_demo_board(cx.snap, frame) {
                        self.float_windows.open_demo(Some(frame));
                    } else {
                        let title = cx
                            .snap
                            .instance(frame)
                            .and_then(|i| cx.snap.nodes.get(&i.node))
                            .map(|n| n.title.clone())
                            .filter(|t| !t.is_empty())
                            .unwrap_or_else(|| "白板".into());
                        self.float_windows.open_board(frame, title);
                    }
                }
                _ => {}
            }
        }
        if !self.dropped.is_empty() {
            let files = std::mem::take(&mut self.dropped);
            self.drop_files(cx, files, true);
        }
        // 窗口窄到放不下聊天面板：自动收起（先于一切排版；之后用户展开不再收回）。
        if let Some(l) = cx.live.as_deref() {
            let v = &l.stage.view;
            cx.chat.fit(cx.theme, [v.size[0] as f32, v.size[1] as f32], v.dpr as f32);
        }
        // 沉浸编辑页开着：聊天面板先收起（左下角的圆钮还在，点了照常叫出来），关上时还原。
        // 闪卡复习页、阅读页同样沉浸（restyle-v3.md P12c、S7）：导航退下、聊天收起。
        let zen = self.page.zen() || self.overlays.recall.studying() || self.overlays.read.zen() || self.play_view.shown();
        match (zen, self.zen_fold) {
            (true, None) => self.zen_fold = Some(std::mem::replace(&mut cx.chat.folded, true)),
            (false, Some(folded)) => {
                cx.chat.folded = folded;
                self.zen_fold = None;
            }
            _ => {}
        }
        let area64 = self.board_area(cx);
        let area = area64.map(|v| v as f32);
        let side = area[0];
        let covers = self.covers();
        let picker_open = self.picker_open();
        let drop_n = self.hover_imports(covers);
        let (theme, snap) = (cx.theme, cx.snap);
        let Some(l) = cx.live.as_deref_mut() else { return };
        let now = l.start.elapsed().as_secs_f64();
        let reduced = crate::os_motion::reduced();
        // 聊天栏拖宽：白板露出来那块左边挪了多少，镜头跟着挪一半，那块的中心点不动。
        l.stage.view.pan[0] += f64::from(cx.chat.take_shift()) * l.stage.view.dpr / 2.0;
        // 相机飞一步；工具条按飞完的当前空间取后台结果。
        l.stage.begin(now, reduced);
        // AI 演示：开讲切到演示板、讲完还原、跟新卡（ai_board.rs）。
        self.ai.tick(cx.chat, snap, &mut l.stage, area64, cx.space.geometry, now, theme);
        // AI 新放的卡落下、挪的卡滑过去（ai_motion.rs）：按白板正在画的那份快照比。
        let ai_moving = l.stage.board.drawn().is_some_and(|c| self.ai_motion.tick(&c.snap, snap.rev, cx.chat.turn.is_some(), &self.gesture.selected, l.stage.view.zoom, theme, now, reduced));
        let here = l.stage.camera.here();
        self.spot.poll(here);
        if cx.out.pending == 0 && l.stage.board.rev() >= Some(snap.rev) {
            self.gesture.settled();
        }
        // 拖动、框选时不算悬停，免得一路掠过的卡片都闪一下；鼠标落在 kb-ui 哪一层上（按钮下面可能压着别的卡）也不算。
        let pointer = l.cursor.filter(|_| !self.gesture.busy()).map(|p| p.map(|v| v as f32));
        let cursor = pointer.filter(|p| self.ui.top(*p) == Layer::BASE);
        if let Some(root) = l.surface.root.as_deref() {
            self.probe.tick(snap, root, theme.wave.points as usize, &l.window);
        }
        let w = l.window.clone();
        self.views.tick(snap, cx.cmd, theme, &cx.chat.pending, &self.overlays.home.material, move || w.request_redraw());
        let w = l.window.clone();
        self.comps.tick(snap, move || w.request_redraw());
        // 正在放（或暂停在）的录音放到哪：按探测到的时长折成 0–1（还没探测好就不画进度点）。
        let track = self.player.now();
        let audio_playing = track.as_ref().and_then(|t| {
            self.probe.shapes().get(&t.src).map(|s| (&*t.src, (t.pos.as_secs_f32() / s.secs.max(0.001)).clamp(0.0, 1.0), t.paused))
        });
        // 播放中按波形步进和 100ms 上限定时重画：白板红点和卡片内进度条/计时都能流畅跳动。
        let hop = track
            .as_ref()
            .filter(|t| !t.paused)
            .and_then(|t| self.probe.shapes().get(&t.src))
            .map(|s| Duration::from_secs_f32((s.secs / theme.wave.points).max(0.03)).min(Duration::from_millis(100)));
        // 拖动预览：祖先也选中的卡跟着框走，不再自己加一次位移（和松手时 board_steps::lifted 同一份规则）。
        let drag = self.gesture.drag_offset(&l.stage.view);
        if drag.is_some() {
            self.gesture.lift(l.stage.board.drawn().map(|c| &*c.snap));
        }
        // 改大小：那张卡按预览尺寸画、中心按偏移挪（松手后等快照时也是）；手柄、对齐线、小签、框选框是编辑记号。
        let grab = crate::canvas::grab(theme, snap, &l.stage.board, &l.stage.view, &self.gesture.selected).filter(|_| self.editing.is_none() && !self.sketch.active());
        let (board_held, board_hover) = self.board_cursor(l, grab, theme);
        let marks = self.gesture.marks(&l.stage.view, grab, l.cursor, &theme.edit, l.stage.view.dpr as f32);
        let sizing = self.gesture.sizing(&l.stage.view);
        let lifting = drag.map(|d| (self.gesture.lifted(), d));
        let ui = Ui {
            cursor,
            selected: &self.gesture.selected,
            shift: self.ai_motion.offsets(),
            drag: match (&lifting, sizing) {
                (Some((ids, d)), _) => Some((ids, *d)),
                (None, Some((ids, d, _))) => Some((ids, d)),
                (None, None) => self.gesture.settling(),
            },
            size: sizing.map(|(_, _, z)| z).or(self.gesture.settling_size()),
            marks,
            editing: match &self.editing {
                Some(Editing::Card(e)) => Some(e.inst),
                _ => None,
            },
            link: self.gesture.link(&l.stage.board),
            bend: self.gesture.bend(&l.stage.view),
            note_edit: match &self.editing {
                Some(Editing::Note(n)) => Some(&n.key),
                _ => None,
            },
            selected_edge: self.gesture.selected_edge.as_ref(),
            ink: self.sketch.active(),
            focus: self.spot.view(),
            sketch: self.sketch.live.as_ref(),
            proposals: &cx.chat.proposals,
            sound: Sounds { shapes: Some(self.probe.shapes()), playing: audio_playing },
            views: Some(self.views.feeds()),
            lift: self.gesture.row_lift(),
            preview: self.float.preview(),
            hidden: self.focus.hidden().or(self.play_view.hidden()),
        };
        // 不透明全屏盖层（主页、日程、闪卡、设置、收集盒、目录、全屏阅读、沉浸编辑页）完全盖住白板时，跳过白板绘制，省去全部白板 CPU/GPU 开销。
        let opaque_cover = (covers && !self.overlays.read.zen())
            || self.page.zen()
            || self.overlays.recall.studying()
            || (self.overlays.read.zen() && !self.overlays.read.half());
        let mut frame = if opaque_cover {
            kb_scene::board::Frame { list: kb_scene::DrawList::default(), drag: Vec::new(), edit: None, animating: false, hover_wait: None }
        } else {
            // 渲染器解不开的图：照片卡近看画占位、远看退回白卡 + 标题。
            l.stage.board.set_missing(l.surface.missing_images());
            l.stage.draw(snap, theme, &ui, now)
        };
        // 非主动拖动（改大小或松手等待快照回写）时把卡片图元并回白板层；主动拖动时在下方浮到收集盒托盘与工具条之上。
        let mut drag_prims = if drag.is_some() {
            std::mem::take(&mut frame.drag)
        } else {
            frame.list.items.append(&mut frame.drag);
            Vec::new()
        };
        let input = l.uin.take();
        let dpr = l.stage.view.dpr as f32;
        let win = [l.stage.view.size[0] as f32, l.stage.view.size[1] as f32];
        let pass = Pass { theme, input: &input, dpr, now, reduced, win, search: self.search.open.then_some(&self.search), zen };
        // 浮条不出的时候：正在编辑卡片（输入框在卡上）、手势进行中（拖动、框选、拖线），树状图和聚焦（只读的临时排布）。
        let none = HashSet::new();
        let paintable = self.editing.is_none() && !self.gesture.busy() && ui.focus.is_none() && !self.focus.active();
        let picked = if paintable { &self.gesture.selected } else { &none };
        let picked_edge = paintable.then_some(self.gesture.selected_edge.as_ref()).flatten();
        let editing_note = matches!(self.editing, Some(Editing::Note(_)));
        // kb-ui 这一帧：从下往上摆。线上的按钮（按这一帧画出来的线放）、提议框的按钮、浮条 → 手绘工具 → 位置栏、工具条、聊天栏；右键菜单盖在它们上面。
        let (board, view) = (&l.stage.board, &l.stage.view);
        self.place = crate::crumbs::located(board.index(), snap, area, here, theme.map.here);
        let tools = Tools { spot: &self.spot };
        let ai = cx.chat.ai.clone();
        // 白板的选中和眼前这块白板告诉聊天栏：输入框上方的小片跟着选中走，星芒菜单的"这块白板"指它（位置栏最里面那个框，不在框里是当前地图框或露出来那块中心的区域，同 nav.rs `open_board`）。
        let shown = self.place.last().copied().or(here).or_else(|| crate::nav::region_here(snap, &l.stage, f64::from(side)));
        cx.chat.set_board(self.gesture.selected.iter().copied(), shown);
        // 让开钮：写入落地后判一遍压没压着；正拖着、编辑着的实例报给命令层，AI 排版绕开它们。
        self.room.update(snap, cx.cmd, cx.out.pending);
        let mut busy: std::collections::HashSet<Id> = HashSet::new();
        if drag.is_some() {
            busy.extend(self.gesture.lifted());
        }
        busy.extend(sizing.map(|(_, _, (id, _))| id));
        if let Some(Editing::Card(e)) = &self.editing {
            busy.insert(e.inst);
        }
        if let Some(b) = self.room.busy(busy) {
            cx.out.tell(Request::Busy(b));
        }
        let ai_marks = crate::ai_board_view::marks(cx.chat, &self.ai, snap, board, here, theme, dpr);
        let ai_row = crate::ai_board_view::row(&self.ai, cx.chat, snap, here);
        let pane = &mut *cx.chat;
        let page_zen = self.page.zen();
        let Self { edges, edge_tags, props, float, menu, toolbar, sketch, bar, crumbs, back, place, ui: st, page, ai_measure, room, .. } = self;
        let mut page_busy = false;
        let mut cover_busy = false;
        let unix = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |t| t.as_secs() as i64);
        let root = l.surface.root.as_deref();
        let pin = PageIn { theme, snap, area, win, input: &input, pointer, dpr, now, unix, reduced, root, feeds: self.views.feeds(), feeds_rev: self.views.rev(), comps: self.comps.parsed(), cfg: &cx.cmd.page, settings: cx.cmd, space: cx.space, today: self.views.today(), ai: &ai, import: &self.import };
        let overlays = &mut self.overlays;
        // 收集盒钮角上的数：上一次数到的（快照换版本才重数，见下面 `inbox.sync`）。
        let waiting = overlays.inbox.waiting;
        let tray = &mut self.tray;
        let mut tray_busy = false;
        let mut float_busy = false;
        let mut covered = false;
        let focus = &mut self.focus;
        let mut focus_busy = false;
        // 播放开着：它铺整窗、画在导航之上（PLAY）；从它里面打开的聚焦看也在那一格、从中间那张飞出来落回去。
        let play = &mut self.play_view;
        let playing = play.shown();
        let full = [0.0, 0.0, win[0], win[1]];
        let idle = kb_ui::Input::default();
        let play_in = play_view::In { theme, snap, area: full, win, input: if focus.inst().is_some() { &idle } else { &input }, root, now, reduced, dpr, layer: PLAY, card: play.hidden().and_then(|i| board.index().rect(i)), hide: playing.then(|| focus.inst()).flatten() };
        let sounds = Sounds { shapes: Some(self.probe.shapes()), playing: audio_playing };
        let mentions = board.drawn().map(|c| &c.basis.mentions);
        let focus_in = if playing {
            focus_view::In { theme, snap, area: full, win, input: &input, root, now, reduced, dpr, card: play.centre(), layer: PLAY, sk: sketch, sounds, mentions }
        } else {
            focus_view::In { theme, snap, area, win, input: &input, root, now, reduced, dpr, card: focus.inst().and_then(|i| board.index().rect(i)), layer: COVER, sk: sketch, sounds, mentions }
        };
        let mut play_busy = false;
        let float_windows = &mut self.float_windows;
        let read_board_picker = &mut self.read_board_picker;
        let read_switch_rect = &mut self.read_switch_rect;
        let portal_picker = &mut self.portal_picker;
        let mut demo_busy = false;
        let float_in = crate::float_window::In {
            theme,
            snap,
            area,
            win,
            input: &input,
            root,
            dpr,
            now,
            reduced,
            target: pane.target,
            space_cfg: cx.space,
            sounds,
        };
        let (fields, mut out) = layers::run(&pass, st, cx.nav, |ui| {
            if let Some(c) = board_held {
                ui.cursor_hold(c);
            }
            // 沉浸时、或盖层页盖住白板时，白板自己的按钮、浮条、工具条、位置栏、张数都退下（桌面盖着，也不该再接指针）。
            covered = zen || covers;
            if !covered {
                ui.layer(LINES, |ui| {
                    edges.frame(ui, theme, board, area, pointer, picked_edge, editing_note, dpr);
                    edge_tags.frame(ui, theme, &board.hits().edge_tags, area, dpr);
                    props.frame(ui, theme, board, dpr);
                    float_busy = float.frame(ui, &float_bar::In { theme, board, snap, selected: picked, d: dpr, side, win, pointer, now, reduced });
                    ui.prims(ai_marks);
                });
                ui.layer(layers::TOOLBAR, |ui| crate::ai_board_view::buttons(ui, ai_row, theme, area, dpr, ai_measure));
                ui.layer(layers::TOOLBAR, |ui| room.buttons(ui, theme, board, area, dpr, ai_measure));
                ui.layer(layers::TOOLBAR, |ui| menu.frame(ui, theme, dpr, [side, 0.0, win[0], win[1]]));
                // 托盘升起时工具条坐在托盘上面（收集盒钮要一直点得到）。
                let rise = tray.rise(theme, now, reduced);
                let drop_hover = drag.is_some()
                    && l.cursor.is_some_and(|p| {
                        tray.panel(theme, area, dpr).is_some_and(|r| kb_ui::geom::contains(r, p.map(|v| v as f32)))
                    });
                let inbox_hover = drag.is_some() && l.cursor.is_some_and(|p| kb_ui::geom::contains(toolbar.inbox_at(), p.map(|v| v as f32)));
                ui.layer(INK, |ui| toolbar.frame(ui, &toolbar::In { theme, area, d: dpr, sk: sketch, waiting, tray: inbox_hover || tray.open, rise }));
                tray_busy = ui.layer(COVER, |ui| tray.frame(ui, &mut overlays.inbox, &pin, drop_hover));
            }
            // 正在拖动的白板卡片叠在托盘与分屏阅读页之上（沉浸编辑页全屏盖住时除外），确保分屏读书时拖摘录卡不会隐形。
            if !page_zen && !drag_prims.is_empty() {
                ui.layer(layers::PAGE, |ui| ui.prims(std::mem::take(&mut drag_prims)));
            }
            // 位置栏、右上工具条要在盖层页、聚焦看之前摆：后摆的画在上面。
            layers::bars(ui, theme, pane, bar, &tools, crumbs, snap, view, here, place, !back.is_empty(), covered);
            // 沉浸编辑页完全盖住窗口时跳过底层盖层页绘制，避免每帧白画整页盖层。
            if !page_zen {
                // 读书（沉浸）自己铺满整窗，别的盖层页由这里铺底。
                if covers && !overlays.read.zen() {
                    layers::cover_back(ui, theme, win);
                }
                for o in overlays.all() {
                    if o.is_open() {
                        cover_busy |= ui.layer(o.layer(), |ui| o.frame(ui, &pin));
                    }
                }
            }
            // 播放、聚焦看、演示/书籍独立白板弹窗：沉浸编辑页开着时桌面盖住了，不画（关纸时露出来）。
            if !page_zen {
                play_busy = play.frame(ui, &play_in);
                focus_busy = focus.frame(ui, &focus_in);
                // 分屏读书且右侧显示主白板（未开读书小窗）时，在右侧白板左上角放「切换工作白板」按钮，避免和左栏顶条混在一起。
                if overlays.read.half() && !float_windows.has_read_open()
                    && let Some((book_title, cur_target)) = overlays.read.reading_target()
                {
                    let split_x = win[0] * overlays.read.split_ratio(theme.ui.read.split);
                    let pad = theme.ui.page.bar_gap * dpr;
                    let label = cur_target.label().to_string();
                    let bs = theme.ui_style("button", &[]);
                    let bh = ui.size("button")[1];
                    let bw = (kb_scene::measure::width(&label, bs.title.size, bs.title.tracking) * dpr + ui.size("icon")[0] + pad * 2.5).min((win[0] - split_x - pad * 2.0).max(140.0 * dpr));
                    let sw_r = [split_x + pad, pad, split_x + pad + bw, pad + bh];
                    *read_switch_rect = sw_r;
                    let cur_choice = match &cur_target {
                        crate::read_page::BoardTarget::Book => crate::board_picker::Choice::Book,
                        crate::read_page::BoardTarget::Main => crate::board_picker::Choice::Main,
                        crate::read_page::BoardTarget::Board { id, name } => crate::board_picker::Choice::Board { id: *id, name: name.clone() },
                    };
                    ui.layer(layers::PAGE, |ui| ui.drop_button(kb_ui::id::Id::new("read_side_switch"), sw_r, &label, read_board_picker.is_open()));
                    read_board_picker.frame(ui, theme, dpr, win, input.pointer, snap, cx.space, crate::board_picker::Mode::Read, &cur_choice, Some(book_title));
                    demo_busy |= read_board_picker.busy();
                }
                demo_busy |= float_windows.frame(ui, &float_in);
                portal_picker.frame(ui, theme, dpr, win, input.pointer, snap, cx.space, crate::board_picker::Mode::Move, &crate::board_picker::Choice::Main, None);
                demo_busy |= portal_picker.busy();
            }
            let panels = layers::panels(ui, theme, pane, snap, view, |ui| {
                page_busy = page.frame(ui, &page_view::In { theme, snap, win, input: &input, root, now, reduced, dpr, sk: sketch, sounds, mentions });
            });
            if let Some(n) = drop_n {
                crate::drop_overlay::frame(ui, theme, win, dpr, n);
            }
            // 白板在最底层、最后报：指针不归任何控件和浮层时才轮到它。
            ui.cursor_over(full, board_hover);
            panels
        });
        let mut focus_acted = false;
        if let Some(act) = self.focus.handle(&out.events, theme, &mut self.sketch) {
            focus_acted = true;
            match act {
                focus_view::Action::Expand(node, inst) => self.page.open(node, Origin::Card(inst)),
                focus_view::Action::Jump(node) => self.goto = Some(Opens::Jump(node)),
                focus_view::Action::Connect(from) => self.search.show_connect(from),
            }
        }
        self.play_view.handle(&out.events, snap, theme);
        if let Some((inst, node, from)) = self.play_view.take_focus() {
            self.focus.open(inst, node, from);
        }
        let float_act = self.float_windows.handle(&out.events, snap);
        let read_side_pick = self.read_board_picker.handle(&out.events);
        if let Some(choice) = self.portal_picker.handle(&out.events) {
            let target = match choice {
                crate::board_picker::Choice::Main => snap.region_named("main").map(|r| r.id),
                crate::board_picker::Choice::Board { id, .. } => Some(id),
                _ => None,
            };
            if let Some(to) = target {
                self.portal_target = Some(to);
                self.sketch.tool = kb_scene::ui::InkTool::Portal;
            }
        }
        if out.events.iter().any(|e| matches!(e, kb_ui::Event::Clicked(i) if *i == kb_ui::id::Id::new("read_side_switch"))) {
            self.read_board_picker.toggle();
        }
        self.page.handle(&out.events, theme, &mut self.sketch);
        if !page_zen {
            for o in self.overlays.all() {
                if o.is_open() {
                    o.handle(&out.events, &pin);
                }
            }
        }
        self.tray.handle(&out.events);
        // 盖住白板的页开着时托盘不出（托盘开着去别的页，回来不该还开着）。
        if covered {
            self.tray.close();
        }
        // 托盘右上的小圆钮：去收集盒页。
        if std::mem::take(&mut self.tray.to_page) {
            cx.open = Some(Opens::Inbox);
        }
        let inbox = &mut self.overlays.inbox;
        inbox.set_tray(self.tray.open);
        // 托盘松手的落点：落在哪个框（没有就是当前空间）、换算成那个空间的局部坐标。卡和整块白板共用这一份。
        let spot = |at: [f32; 2]| {
            let here = l.stage.camera.here();
            let into = Self::frame_at_board(&l.stage.board, at, &HashSet::new()).or(here);
            let raw = l.stage.view.to_world([at[0] as f64, at[1] as f64]);
            let pos = if into == here {
                raw
            } else if let Some(c) = l.stage.board.drawn() {
                c.spaces.convert(here, into, raw)
            } else {
                kb_layout::space::Spaces::of(snap, cx.space.geometry).convert(here, into, raw)
            };
            (into, pos)
        };
        // 单张卡：收集盒里的散卡 `place`；收集盒白板里的卡已经有实例，`move` 它本身（不多出一个实例，一步、一次撤销）。
        if let Some((node, from, at)) = self.tray.take_drop() {
            let (into, pos) = spot(at);
            match from {
                Some(inst) => _ = cx.out.send(Request::Act("move", crate::board_steps::move_args(snap, inst, pos, into))),
                None => _ = cx.out.send(Request::Act("place", crate::board_steps::place_args(snap, serde_json::json!(node), pos, into, None))),
            }
        }
        // 收集盒托盘拖出整块白板：摆的是那块白板本身（连同里面的卡、子白板、排版），不另建、不复制；一次操作、一次撤销。
        // 演示板是一个框：保留它并挪到落点；收回的子白板也是一个框（在架子上）：挪回落点；独立的白板是一个区域：nest_board 把它整块搬进来成为子白板。
        if let Some((board, at)) = self.tray.take_drop_board() {
            let (into, pos) = spot(at);
            match board.frame.and_then(|f| snap.instance(f)) {
                Some(frame) if snap.nodes.get(&frame.node).is_some_and(kb_domain::demo::is_demo) => {
                    _ = cx.out.send(Request::Act("batch", serde_json::json!({ "commands": crate::demo_steps::keep_at(frame, crate::board_steps::move_args(snap, frame.id, pos, into)) })))
                }
                Some(frame) => _ = cx.out.send(Request::Act("move", crate::board_steps::move_args(snap, frame.id, pos, into))),
                None => {
                    let mut args = crate::board_steps::spot_args(snap, pos, into);
                    args["board"] = serde_json::json!(board.region);
                    _ = cx.out.send(Request::Act("nest_board", args));
                }
            }
        }
        // 还在讲的演示板讲完才进收集盒；页没开时也要数待整理几张：快照换了版本就问一次（开着时重取整份）。
        inbox.running(cx.chat.turn.as_ref().and(crate::ai_board::this_turn(cx.chat)).and_then(|(b, _)| kb_domain::demo::frame(snap, b)));
        inbox.sync(snap.rev);
        let ai_click = crate::ai_board_view::clicked(&out.events, snap, here);
        let room_click = self.room.clicked(&out.events);
        cx.chat.inbox_count = (inbox.waiting > 0).then_some(inbox.waiting as u32);
        // 右上"白板 | 目录"：进目录停在眼前这块白板（同聊天"这块白板"认的那一块）。
        // 目录档自己也画这颗钮（点当前那一档照样发事件），所以只认白板露着时的。
        if !covered && crate::board_list::to_list(&out.events) {
            cx.open = Some(Opens::List(cx.chat.board.and_then(|b| b.here)));
        }
        if let Some(o) = cx.nav.clicked(&out.events) {
            // 导航条上的页是并列的：切过去不记来源，来源栈清掉（escape.rs）。
            if o.is_place() {
                self.came_from.clear();
                self.skip_from = true;
            }
            cx.open = Some(o);
        }

        let mut done = false;
        let mut send_key = false;
        let (pane, search, editing, page, focus, overlays, float_windows, read_board_picker, portal_picker) = (&mut *cx.chat, &mut self.search, &mut self.editing, &mut self.page, &mut self.focus, &mut self.overlays, &mut self.float_windows, &mut self.read_board_picker, &mut self.portal_picker);
        let mut typed = (false, None);
        let (egui, again) = l.egui.run(&l.window, (out.cursor, out.cursor_held), |ctx| {
            // 顶层焦点仲裁：搜索浮层开着时互斥路由，仅渲染 search_overlay，防止底层输入框 / 弹窗 / 编辑页双消费按键或抢焦。
            if search.open {
                search_overlay::field(ctx, search, theme, win, dpr);
                return;
            }
            // 选白板的弹层开着时只有它的搜索框打字（别的输入框画在最上面，会穿过弹层）。
            if !page_zen && overlays.list.picking() {
                crate::overlays::Overlay::field(&mut overlays.list, ctx, &pin);
                return;
            }
            if picker_open {
                float_windows.field(ctx, theme, dpr);
                read_board_picker.field(ctx, theme, dpr);
                portal_picker.field(ctx, theme, dpr);
                return;
            }
            // 编辑页和聚焦看同时只有一边在打字（展开时聚焦看先收掉打字）。
            let (p, f) = (page.keys(ctx, dpr), focus.keys(ctx, dpr));
            typed = (p.0 || f.0, p.1.or(f.1));
            done = match editing.as_mut() {
                Some(Editing::Card(e)) => edit::show(ctx, theme, e, frame.edit.as_ref(), dpr) == Ending::Commit,
                Some(Editing::Note(n)) => note_edit::show(ctx, n, &l.stage.board, theme, l.stage.view.zoom as f32, dpr) == Ending::Commit,
                Some(Editing::Sheet(s)) => sheet_edit::show(ctx, s, if overlays.home.open { overlays.home.pills() } else { &l.stage.board.hits().pills }, theme, dpr) == Ending::Commit,
                Some(Editing::Name(n)) => name_edit::show(ctx, n, l.stage.board.index().name_rect(n.inst), theme, dpr) == Ending::Commit,
                None => false,
            };
            send_key = pane.fields(ctx, &fields, theme, dpr);
            // 编辑页 / 聚焦看正接管键盘时清掉任何可能被 egui 顺手赋上的焦点（如上一帧残留的 Tab 焦移）。
            if page.typing() || focus.typing() {
                crate::egui_layer::blur(ctx);
            }
            // 盖层页自己的输入框（沉浸编辑页打开时底层盖层挂起，不画 egui 框以免穿层叠画与抢焦）。
            if !page_zen {
                float_windows.field(ctx, theme, dpr);
                read_board_picker.field(ctx, theme, dpr);
                for o in overlays.all() {
                    if o.is_open() {
                        o.field(ctx, &pin);
                    }
                }
            }
        });
        let effects: Vec<Effect> = self.overlays.all().into_iter().flat_map(|o| o.take()).collect();
        let tool = self.tool_intents(cx.out, &out.events, theme, snap.rev);
        let mut list = frame.list;
        list.items.append(&mut out.list.items);
        let presented = l.surface.present(&list, egui);
        // 编辑页的写回先发，撤销 / 重做跟在后面（撤的是刚写回的那次）。
        for r in self.page.take_requests().into_iter().chain(self.focus.take_requests()) {
            cx.out.send(r);
        }
        let media_opens: Vec<_> = self.page.take_media().into_iter().chain(self.focus.take_media()).collect();
        let audio_seeks: Vec<_> = self.page.take_seeks().into_iter().chain(self.focus.take_seeks()).collect();
        match typed.1 {
            Some(End::Undo) => self.undo(cx.snap, cx.out, Request::Undo),
            Some(End::Redo) => self.undo(cx.snap, cx.out, Request::Redo),
            _ => {}
        }
        // 全局状态条上的撤销图标：等于 Ctrl+Z。
        if cx.nav.notice.undo_clicked(&out.events) {
            self.undo(cx.snap, cx.out, Request::Undo);
        }
        let save = self.page.wake(theme, now).into_iter().chain(self.focus.wake(theme, now)).min();
        let hover_wake = frame.hover_wait.map(Duration::from_secs_f64);
        let retry = (!presented).then_some(Duration::from_millis(16));
        let notice = cx.nav.notice.wake(theme);
        l.next_repaint = [again, hop, save, hover_wake, retry, notice].into_iter().flatten().min().map(|d| Instant::now() + d);
        for (src, m) in media_opens {
            self.play_path(cx, &src, m);
        }
        for (src, frac) in audio_seeks {
            if let Some(root) = cx.live.as_deref().and_then(|l| l.surface.root.as_deref())
                && let Some(shape) = self.probe.shapes().get(&src)
            {
                self.player.seek_file(root, &src, frac, shape.secs);
            }
        }
        if let Some(act) = float_act {
            match act {
                crate::float_window::Action::Switch { mode, choice } => match mode {
                    crate::board_picker::Mode::Demo => {
                        let next = match choice {
                            crate::board_picker::Choice::NewDemo => kb_ai::Target::NewDemo,
                            crate::board_picker::Choice::Main => kb_ai::Target::Main,
                            crate::board_picker::Choice::Board { id, .. } => kb_ai::Target::Board(id),
                            crate::board_picker::Choice::Book => kb_ai::Target::Session,
                        };
                        cx.chat.target = next;
                        self.open_target(cx, next);
                    }
                    crate::board_picker::Mode::Read => {
                        self.switch_read_board(cx, choice);
                    }
                    // 浮动小窗的切换器只有上面两种。
                    crate::board_picker::Mode::Move => {}
                },
                crate::float_window::Action::KeepDemo(board) => {
                    cx.out.send(Request::KeepDemo { board, centre: crate::focus::home(cx.snap) });
                }
            }
        }
        if let Some(choice) = read_side_pick {
            self.switch_read_board(cx, choice);
        }
        for e in effects {
            self.apply(cx, e);
        }
        // 阅读页要白板对到哪张卡（读书白板的第一张、刚摘上去的那张）就对过去。
        let drawn = cx.live.as_ref().and_then(|l| l.stage.board.drawn()).map(|c| c.snap.clone());
        let read = &mut self.overlays.read;
        if let Some(node) = read.board.take().or_else(|| drawn.and_then(|s| read.take_placed(&s))) {
            self.show_beside(cx, node);
        }
        let Some(l) = cx.live.as_deref_mut() else { return };
        if frame.animating || ai_moving || page_busy || focus_busy || focus_acted || demo_busy || self.goto.is_some() || play_busy || cover_busy || tray_busy || float_busy || typed.0 || l.stage.camera.flying() || out.animating || self.spot.busy() || again.is_some_and(|d| d.is_zero()) {
            l.window.request_redraw();
        }
        // 编辑的卡不在当前空间里了（关掉了它所在的单独的板、开了别的）：输入框没处放，保存并结束。
        let here = l.stage.camera.here();
        let left = matches!(&self.editing, Some(Editing::Card(e)) if here.is_some_and(|h| !kb_layout::space::ancestors(snap, e.inst).skip(1).any(|i| i.id == h)));
        if done || left {
            self.finish_edit(cx);
        }
        if let Some(act) = ai_click {
            self.ai_act(cx, act);
        }
        if let Some(frame) = room_click {
            cx.out.send(Request::Act("make_room", serde_json::json!({ "frame": frame })));
        }
        self.intents(cx, &out, send_key, tool);
        if out.escape {
            self.escape(cx);
        }
    }
}

/// Ctrl+Z 撤销，Ctrl+Shift+Z / Ctrl+Y 重做（白板和能撤的盖层页共用）。
fn undo_key(c: &str, ctrl: bool, shift: bool) -> Option<Request> {
    match (c.to_ascii_lowercase().as_str(), ctrl, shift) {
        ("z", true, false) => Some(Request::Undo),
        ("z", true, true) | ("y", true, _) => Some(Request::Redo),
        _ => None,
    }
}
