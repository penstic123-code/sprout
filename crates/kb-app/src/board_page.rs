//! 白板页面：白板专属的状态（手势、编辑、拖动预览、工具条、位置栏、线按钮、提议、调色盘、手绘）和它的 `Page` 实现：
//! 输入路由（鼠标落在 kb-ui 哪一层登记过的地方就不给白板，命中表在 kb-ui hits.rs）、命令线程回复的去处、每帧的画法。
//! 点按和编辑在 canvas.rs，镜头和跳转在 nav.rs，各工具条的意图分发在 intents.rs。
//! 快捷键：F 聚焦选中的卡，P 播放（play_view.rs；播放开着时键盘只给它），回车打开选中的那一张（卡聚焦看；区域不走回车，点它的名字飞过去），Esc 按 nav.rs `escape` 的顺序退一步（盖层页开着时键盘只给那一页，见 overlays.rs），Ctrl+F 搜索，Ctrl+L 整理当前空间的布局，Ctrl+Z / Ctrl+Y 撤销重做，
//! Ctrl+V 粘贴图片或文件（命令线程读剪贴板，回来后和拖进来的文件同走 drop_in.rs）。

use std::{
    collections::{HashMap, HashSet},
    path::PathBuf,
};

use kb_domain::Id;
use kb_scene::skins::Sounds;
use kb_ui::UiState;

use crate::{
    board_after::After,
    board_scene::{Scene, playing},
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
    ops::Request,
    overlays::{Overlays, PageIn},
    page::{Cx, Event, Opens, Page},
    page_view::{self, Origin, PageView},
    player::Player,
    proposal_bar::ProposalBar,
    read_page::ReadPage,
    recall_page,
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
    /// 套索圈中笔迹的「存为图片」条和它的后台存盘（stroke_bar.rs / stroke_save.rs）。
    pub stroke_bar: crate::stroke_bar::StrokeBar,
    pub stroke_save: crate::stroke_save::StrokeSave,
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
    /// 正在编辑的卡或线上的批注。
    pub editing: Option<Editing>,
    /// 切页 / 收口时来不及借 `Cx` 发出的编辑刷盘请求，下一帧开头或退出时发出。
    pub(crate) pending_edits: Vec<Request>,
    /// 触笔的压力 0–1；鼠标没有压力，固定为 1。
    pub pressure: f64,
    /// 这一批拖进来的文件：winit 一个文件来一个事件，攒到下一帧一起放（横向排开、一次撤销）。
    pub dropped: Vec<PathBuf>,
    /// 拖着悬在窗口上、还没松手的文件（winit `HoveredFile`，每个一个事件）：蒙层按它出（drop_overlay.rs）。
    pub(crate) hover: Vec<PathBuf>,
    /// 导航的＋点了（或 Ctrl+Alt+N）：这一帧末尾发"建一张收集盒草稿"，回来时沉浸打开它。
    pub new_paper: bool,
    /// 别的页面（个人页的聊天）点了白板上的卡 / 区域：外壳切回白板之后，下一帧（有 `Cx`）再去。
    pub(crate) goto: Option<Opens>,
    /// 沉浸编辑页开着时：打开前聊天面板收没收起（打开时收起、关上时还原；中途左下圆钮叫出来的照常用面板自己的开关）。
    pub(crate) zen_fold: Option<bool>,
    /// 录音的波形和时长（后台探测）、放声音的线程、白板录音卡波形横向拖拽跳转状态。
    pub probe: Probe,
    pub player: Player,
    pub scrub: Option<(std::sync::Arc<str>, kb_scene::draw::Rect, f32)>,
    /// 按在已选中表格的格子 / ＋上：松手没拖才生效（canvas.rs `release`）。
    pub tap: Option<kb_scene::components::Hit>,
    /// 视图组件的行（后台出数，views.rs）。
    pub views: Views,
    /// 页面上的组件（快照换了才在后台解析，comps.rs）。
    pub(crate) comps: crate::comps::Comps,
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
    pub(crate) ai_measure: crate::measure::Measure,
    /// AI 落卡、挪卡的动画（ai_motion.rs）：白板按它的偏移画；点步骤片重放也走它。
    pub ai_motion: crate::ai_motion::AiMotion,
    /// 通用浮动小窗管理器（float_window.rs）：多小窗、拖动移动、缩放、最小化条、全屏切换、单张卡片对照、演示窗与读书白板。
    pub float_windows: crate::float_window::FloatWindows,
    /// 阅读分屏下右侧主白板左上角的统一可搜索白板切换器（切回主白板后也能再切别的白板或本书弹窗）。
    pub read_board_picker: crate::board_picker::BoardPicker,
    pub(crate) read_switch_rect: kb_scene::draw::Rect,
    /// 工具条「传送门」钮打开的目的地选择器（复用 `board_picker.rs`）和已选中的目的地 id。
    pub portal_picker: crate::board_picker::BoardPicker,
    pub portal_target: Option<Id>,
    /// 右键 / "⋯" 的"移到…"：选择器挑的白板就是这些实例的新去处（空 = 选择器是给传送门挑目标用的）。
    pub moving: Vec<Id>,
    /// 各张地图持久化的镜头与排序缓存（`map_state` 表，键为 `"main"` 或独立地图框实例 id）。
    pub map_views: HashMap<String, kb_domain::MapView>,
    pub map_ord: HashMap<String, i64>,
    pub(crate) maps_loaded: bool,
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
            stroke_bar: Default::default(),
            stroke_save: Default::default(),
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
            tap: None,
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
            moving: Vec::new(),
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
        self.float_windows.close_memos();
        out.append(&mut self.float_windows.take_written());
        out
    }

    /// 有盖层页盖着白板。
    pub fn covers(&mut self) -> bool {
        self.overlays.top().is_some()
    }

    /// 悬着的文件松手会进收集盒时有几个（蒙层要出）；沉浸编辑页开着时它们插进纸里，不出。covered：有盖层页盖着白板。
    pub(crate) fn hover_imports(&self, covered: bool) -> Option<usize> {
        (!self.page.zen() && !self.hover.is_empty() && crate::drop_in::imports(&self.hover, covered)).then_some(self.hover.len())
    }

    /// 命令线程发来的设置（开机、设置页改完）：设置页显示它，白板的笔换成默认笔和颜色。
    pub(crate) fn look(&mut self, s: &crate::settings::Settings) {
        self.overlays.settings.set_look(&s.look);
        self.sketch.brush.clone_from(&s.look.pen.brush);
        self.sketch.color = s.look.pen.color();
        self.overlays.read.pick = s.look.pick_take;
        self.toolbar.set_layout(s.look.toolbar.as_deref());
        self.overlays.recall.reveal = recall_page::Reveal::named(&s.look.reveal);
    }

    /// 白板露出来的那块（layers.rs `board_area`：导航条下面、聊天面板右边），屏幕物理像素 [x0, y0, x1, y1]：飞相机按它取景。窗口建好之前是空的。
    pub fn board_area(&self, cx: &Cx) -> [f64; 4] {
        let Some(l) = cx.live.as_ref() else { return [0.0; 4] };
        let v = &l.stage.view;
        layers::board_area(cx.theme, cx.chat.side(cx.theme, v.size[0] as f32 / v.dpr as f32), [v.size[0] as f32, v.size[1] as f32], v.dpr as f32).map(f64::from)
    }

    /// 阅读页右边的白板对到这张卡：镜头跳过去（不留选中），一半时再挪到右半边的中间。
    pub(crate) fn show_beside(&mut self, cx: &mut Cx, node: Id) {
        self.jump(cx, node);
        self.gesture.sel.clear();
        let shift = self.overlays.read.half().then(|| f64::from(cx.theme.ui.read.split) / 2.0);
        if let (Some(l), Some(k)) = (cx.live.as_deref_mut(), shift) {
            l.stage.view.pan[0] += l.stage.view.size[0] * k;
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
        !self.search.open && (self.card_editing() || self.page.typing() || self.focus.typing() || self.page.armed() || self.focus.armed())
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
            self.close_popups();
            self.menu.close();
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
                o.recall.study_from_page(Some(deck));
            }
            Opens::Settings => o.settings.show(),
            Opens::Inbox => o.inbox.show(),
            Opens::Read => o.read.show(),
            Opens::List(at) => o.list.show(at),
            Opens::Search => self.search.show(self.overlays.recall.open),
            Opens::New => self.new_paper = true,
            Opens::Memo => self.float_windows.open_memo(),
            // 要快照的几样留到下一帧开头做（那时有 `Cx`；在画之前，不闪一帧）。
            Opens::Jump(_) | Opens::JumpInst(_) | Opens::Focus(_) | Opens::Book(_) | Opens::Demo(_) => self.goto = Some(what),
        }
        if !self.covers() {
            self.came_from.clear();
        }
        true
    }

    fn frame(&mut self, cx: &mut Cx) {
        let zen = self.prepare(cx);
        let Some(Scene { area, side, covers, picker_open, drop_n, now, reduced, here, ai_moving, pointer, track, hop, dragging, board_held, board_hover, frame, mut drag_prims, sizing_inst, spot_free }) = self.scene(cx) else { return };
        let (theme, snap) = (cx.theme, cx.snap);
        let Some(l) = cx.live.as_deref_mut() else { return };
        self.page.set_focused(l.focused);
        self.focus.set_focused(l.focused);
        let audio_playing = playing(&track, &self.probe);
        let input = l.uin.take();
        let dpr = l.stage.view.dpr as f32;
        let win = [l.stage.view.size[0] as f32, l.stage.view.size[1] as f32];
        let pass = Pass { theme, input: &input, dpr, now, reduced, win, search: self.search.open.then_some(&self.search), zen, peek: zen && self.nav_peek() };
        // 浮条不出的时候：正在编辑卡片（输入框在卡上）、手势进行中（拖动、框选、拖线），树状图和聚焦（只读的临时排布）。
        let none = HashSet::new();
        let paintable = self.editing.is_none() && !self.gesture.busy() && spot_free && !self.focus.active();
        let picked = if paintable { self.gesture.sel.cards() } else { &none };
        let picked_edge = paintable.then_some(self.gesture.sel.edge()).flatten();
        let picked_strokes = if paintable { self.gesture.sel.strokes() } else { &none };
        let editing_note = matches!(self.editing, Some(Editing::Note(_)));
        // kb-ui 这一帧：从下往上摆。线上的按钮（按这一帧画出来的线放）、提议框的按钮、浮条 → 手绘工具 → 位置栏、工具条、聊天栏；右键菜单盖在它们上面。
        let (board, view) = (&l.stage.board, &l.stage.view);
        self.place = crate::crumbs::located(board.index(), snap, area, here, theme.map.here);
        let tools = Tools { spot: &self.spot };
        let ai = cx.chat.ai.clone();
        // 白板的选中和眼前这块白板告诉聊天栏：输入框上方的小片跟着选中走，星芒菜单的"这块白板"指它（位置栏最里面那个框，不在框里是当前地图框或露出来那块中心的区域，同 nav.rs `open_board`）。
        let shown = self.place.last().copied().or(here).or_else(|| crate::nav::region_here(snap, &l.stage, f64::from(side)));
        cx.chat.set_board(self.gesture.sel.cards().iter().copied(), shown);
        // 让开钮：写入落地后判一遍压没压着；正拖着、编辑着的实例报给命令层，AI 排版绕开它们。
        self.room.update(snap, cx.cmd, cx.out.pending);
        let mut busy: std::collections::HashSet<Id> = HashSet::new();
        if dragging {
            busy.extend(self.gesture.lifted());
        }
        busy.extend(sizing_inst);
        if let Some(Editing::Card(e)) = &self.editing {
            busy.insert(e.inst);
        }
        if let Some(b) = self.room.busy(busy) {
            cx.out.tell(Request::Busy(b));
        }
        let ai_marks = crate::ai_board_view::marks(cx.chat, &self.ai, snap, board, here, theme, dpr);
        let ai_row = crate::ai_board_view::row(&self.ai, cx.chat, snap, here);
        let pane = &mut *cx.chat;
        // 聊天栏的标题链接用白板缓存里的同一份规则（单一来源）。
        if let Some(c) = board.drawn() {
            pane.links.adopt(c.basis.mentions.titles());
        }
        let page_zen = self.page.zen();
        let Self { edges, edge_tags, props, float, stroke_bar, menu, toolbar, sketch, bar, crumbs, back, place, ui: st, page, ai_measure, room, .. } = self;
        let mut page_busy = false;
        let mut cover_busy = false;
        let unix = kb_command::clock::now();
        let root = l.surface.root.as_deref();
        let pin = PageIn { theme, snap, area, win, input: &input, pointer, dpr, now, unix, reduced, root, feeds: self.views.feeds(), feeds_rev: self.views.rev(), comps: self.comps.parsed(), cfg: &cx.cmd.page, settings: cx.cmd, space: cx.space, today: self.views.today(), ai: &ai, import: &self.import, floats: self.float_windows.has_any() };
        let overlays = &mut self.overlays;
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
            main_board: &cx.cmd.space.default_board,
            sounds,
            window: Some(&l.window),
        };
        let (fields, out) = layers::run(&pass, st, cx.nav, |ui| {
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
                    let bounds = (!picked_strokes.is_empty())
                        .then(|| kb_scene::ink::export::bounds(&board.placed_strokes(Some(picked_strokes), view), theme))
                        .flatten()
                        .map(|b| {
                            let (a, z) = (view.to_screen([b[0], b[1]]), view.to_screen([b[2], b[3]]));
                            [a[0] as f32, a[1] as f32, z[0] as f32, z[1] as f32]
                        });
                    stroke_bar.frame(ui, &crate::stroke_bar::In { theme, bounds, with_cards: !picked.is_empty(), d: dpr, side, win });
                    ui.prims(ai_marks);
                });
                ui.layer(layers::TOOLBAR, |ui| crate::ai_board_view::buttons(ui, ai_row, theme, area, dpr, ai_measure));
                ui.layer(layers::TOOLBAR, |ui| room.buttons(ui, theme, board, area, dpr, ai_measure));
                ui.layer(layers::TOOLBAR, |ui| menu.frame(ui, theme, dpr, [side, 0.0, win[0], win[1]]));
                // 托盘升起时工具条坐在托盘上面（条角上的待整理数要一直点得到）。
                let rise = tray.rise(theme, now, reduced);
                let drop_hover = dragging
                    && l.cursor.is_some_and(|p| {
                        tray.panel(theme, area, dpr).is_some_and(|r| kb_ui::geom::contains(r, p.map(|v| v as f32)))
                    });
                ui.layer(INK, |ui| toolbar.frame(ui, &toolbar::In { theme, area, d: dpr, sk: sketch, rise, dragging }));
                tray_busy = ui.layer(COVER, |ui| tray.frame(ui, &mut overlays.inbox, &pin, drop_hover));
            }
            // 正在拖动的白板卡片叠在托盘与分屏阅读页之上（沉浸编辑页全屏盖住时除外），确保分屏读书时拖摘录卡不会隐形。
            if !page_zen && !drag_prims.is_empty() {
                ui.layer(layers::PAGE, |ui| ui.prims(std::mem::take(&mut drag_prims)));
            }
            // 位置栏、右上工具条要在盖层页、聚焦看之前摆：后摆的画在上面。
            layers::bars(ui, theme, pane, bar, &tools, crumbs, snap, view, area, here, place, !back.is_empty(), covered);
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
                demo_busy |= overlays.read.side_switch(ui, read_board_picker, read_switch_rect, &crate::read_page::SideSwitch { theme, snap, space: cx.space, main: &cx.cmd.space.default_board, win, dpr, pointer: input.pointer, in_window: float_windows.has_read_open() });
                demo_busy |= float_windows.frame(ui, &float_in);
                portal_picker.frame(ui, theme, dpr, win, input.pointer, snap, cx.space, crate::board_picker::Mode::Move, &crate::board_picker::Choice::Main, None, &cx.cmd.space.default_board);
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
        // 「记一笔」小窗关了（×、Esc）：有字就落进收集盒一张新卡，状态条给撤销（空的什么都不建）。
        for req in self.float_windows.take_written() {
            if cx.out.send(req) {
                cx.nav.notice.show("已记入收集盒", true);
            }
        }
        let read_side_pick = self.read_board_picker.handle(&out.events);
        if let Some(choice) = self.portal_picker.handle(&out.events) {
            let target = match choice {
                crate::board_picker::Choice::Main => snap.region_named(&cx.cmd.space.default_board).map(|r| r.id),
                crate::board_picker::Choice::Board { id, .. } => Some(id),
                _ => None,
            };
            if let Some(to) = target {
                let moving = std::mem::take(&mut self.moving);
                if moving.is_empty() {
                    self.portal_target = Some(to);
                    self.sketch.tool = kb_scene::ui::InkTool::Portal;
                } else if let Some(space) = crate::board_picker::space_of(snap, &cx.cmd.space.default_board, crate::board_picker::key_of(snap, &cx.cmd.space.default_board, &choice)) {
                    self.gesture.sel.clear();
                    if cx.out.send(Request::act("gather", serde_json::json!({ "ids": moving, "bring": Vec::<Id>::new(), "region": space.region(), "parent": space.parent() }))) {
                        cx.nav.notice.show("已移走", true);
                    }
                }
            }
        }
        if !self.portal_picker.is_open() {
            self.moving.clear();
        }
        if out.events.iter().any(|e| matches!(e, kb_ui::Event::Clicked(i) if *i == kb_ui::id::Id::new(crate::read_page::SIDE_SWITCH))) {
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
        self.tray.handle(&out.events, &mut self.overlays.inbox);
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
                Some(inst) => _ = cx.out.send(Request::act("move", kb_command::at_args(snap, &cx.cmd.space, pos, into, &[("instance", serde_json::json!(inst))]))),
                None => _ = cx.out.send(Request::act("place", kb_command::at_args(snap, &cx.cmd.space, pos, into, &[("node", serde_json::json!(node)), ("style", serde_json::json!(null))]))),
            }
        }
        // 收集盒托盘拖出整块白板：摆的是那块白板本身（连同里面的卡、子白板、排版），不另建、不复制；一次操作、一次撤销。
        // 演示板是一个框：保留它并挪到落点；收回的子白板也是一个框（在架子上）：挪回落点；独立的白板是一个区域：nest_board 把它整块搬进来成为子白板。
        if let Some((board, at)) = self.tray.take_drop_board() {
            let (into, pos) = spot(at);
            match board.frame.and_then(|f| snap.instance(f)) {
                Some(frame) if snap.nodes.get(&frame.node).is_some_and(kb_domain::demo::is_demo) => {
                    _ = cx.out.send(Request::act("batch", serde_json::json!({ "commands": crate::demo_steps::keep_at(frame, kb_command::at_args(snap, &cx.cmd.space, pos, into, &[("instance", serde_json::json!(frame.id))])) })))
                }
                Some(frame) => _ = cx.out.send(Request::act("move", kb_command::at_args(snap, &cx.cmd.space, pos, into, &[("instance", serde_json::json!(frame.id))]))),
                None => {
                    let args = kb_command::at_args(snap, &cx.cmd.space, pos, into, &[("board", serde_json::json!(board.region))]);
                    _ = cx.out.send(Request::act("nest_board", args));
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
        let over_ui = pointer.is_some_and(|p| self.ui.top(p) != kb_ui::Layer::BASE);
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
                Some(Editing::Card(e)) => edit::show(ctx, theme, e, frame.edit.as_ref(), over_ui, dpr) == Ending::Commit,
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
        let busy = page_busy || focus_busy || demo_busy || play_busy || cover_busy || tray_busy || float_busy;
        self.finish(cx, After { out, frame, egui, again, typed, done, send_key, focus_acted, float_act, read_side_pick, ai_click, room_click, hop, ai_moving, busy, now });
    }
}
