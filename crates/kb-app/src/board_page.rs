//! 白板页面：白板专属的状态（手势、编辑、拖动预览、工具条、位置栏、线按钮、提议、调色盘、手绘）和它的 `Page` 实现：
//! 输入路由（鼠标落在 kb-ui 哪一层登记过的地方就不给白板，命中表在 kb-ui hits.rs）、命令线程回复的去处、每帧的画法。
//! 点按在 canvas.rs，建东西在 board_create.rs，编辑的开始与保存在 edit_flow.rs，每帧的三步在 board_frame.rs，镜头和跳转在 nav.rs，各工具条的意图分发在 intents.rs。
//! 快捷键：F 聚焦选中的卡，P 播放（play_view.rs；播放开着时键盘只给它），回车打开选中的那一张（卡聚焦看；区域不走回车，点它的名字飞过去），Esc 按 nav.rs `escape` 的顺序退一步（盖层页开着时键盘只给那一页，见 overlays.rs），Ctrl+F 搜索，Ctrl+L 整理当前空间的布局，Ctrl+Z / Ctrl+Y 撤销重做，
//! Ctrl+V 粘贴图片或文件（命令线程读剪贴板，回来后和拖进来的文件同走 drop_in.rs）。

use std::{
    collections::HashMap,
    path::PathBuf,
};

use kb_domain::Id;
use kb_ui::UiState;

use crate::{
    board_after::After,
    board_frame::{Taken, Typed},
    board_bar::Bar,
    board_menu::BoardMenu,
    crumbs::Crumbs,
    edge_bar::EdgeBar,
    edge_tags::EdgeTags,
    edit::Editing,
    focus_view::FocusView,
    play_view::PlayView,
    float_bar::FloatBar,
    media_probe::Probe,
    views::Views,
    interact::Interact,
    layers,
    ops::Request,
    overlays::Overlays,
    page::{Cx, Event, Opens, Page},
    page_view::PageView,
    player::Player,
    proposal_bar::ProposalBar,
    read_page::ReadPage,
    recall_page,
    search::Search,
    sketch::Sketcher,
    toolbar::Toolbar,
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

    /// 一帧：准备 → 画白板 → 画 kb-ui（`draw`）→ 收各层的结果（`take_results`）→ egui 输入框（`type_in`）→ 收尾（`finish`）。三步在 board_frame.rs。
    fn frame(&mut self, cx: &mut Cx) {
        let zen = self.prepare(cx);
        let Some(mut sc) = self.scene(cx) else { return };
        let Some(sh) = self.shared(cx, &sc, zen) else { return };
        let Some(d) = self.draw(cx, &sh, &mut sc) else { return };
        let t = self.take_results(cx, &sh, &d);
        let Some(e) = self.type_in(cx, &sh, &sc, &d) else { return };
        let Taken { focus_acted, float_act, read_side_pick, ai_click, room_click } = t;
        let Typed { egui, again, typed, done, send_key } = e;
        let after = After { out: d.out, frame: sc.frame, egui, again, typed, done, send_key, focus_acted, float_act, read_side_pick, ai_click, room_click, hop: sc.hop, ai_moving: sc.ai_moving, busy: d.busy, now: sh.now };
        self.finish(cx, after);
    }
}
