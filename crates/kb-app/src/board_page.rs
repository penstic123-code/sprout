//! 白板页面：白板专属的状态（手势、编辑、拖动预览、工具条、面包屑、线按钮、提议、调色盘、手绘）和它的 `Page` 实现：
//! 输入路由（鼠标落在 kb-ui 哪一层登记过的地方就不给白板，命中表在 kb-ui hits.rs）、命令线程回复的去处、每帧的画法。
//! 点按和编辑在 canvas.rs，镜头和跳转在 nav.rs，各工具条的意图分发在 intents.rs。
//! 快捷键：F 聚焦选中的卡，回车打开选中的那一张（卡聚焦看、文件夹和区域进子白板），Esc 按 nav.rs `escape` 的顺序退一步，Ctrl+F 搜索，Ctrl+L 整理当前空间的布局，Ctrl+Z / Ctrl+Y 撤销重做，
//! Ctrl+V 粘贴图片或文件（命令线程读剪贴板，回来后和拖进来的文件同走 drop_in.rs）。

use std::{
    collections::HashSet,
    path::PathBuf,
    time::{Duration, Instant},
};

use kb_domain::Id;
use kb_scene::{Ui, skins::Sounds};
use kb_ui::{Layer, UiState};
use winit::{
    event::{ElementState, MouseButton, MouseScrollDelta, TouchPhase, WindowEvent},
    keyboard::{Key, NamedKey},
};

use crate::{
    board_bar::{Bar, Tools},
    board_menu::BoardMenu,
    crumbs::Crumbs,
    edge_bar::EdgeBar,
    edit::{self, Editing},
    focus_view::{self, FocusView},
    float_bar::{self, FloatBar},
    inbox_page::{self, InboxPage},
    list_page::{self, ListPage},
    media_probe::Probe,
    views::Views,
    interact::Interact,
    layers::{self, INK, LINES, Pass, Panels},
    note_edit,
    sheet_edit,
    ops::{Reply, Request},
    page::{Cx, Event, Opens, Page},
    page_keys::End,
    page_view::{self, Origin, PageView},
    plan_page::{self, PlanPage},
    player::Player,
    proposal_bar::ProposalBar,
    read_page::{self, ReadPage},
    recall_page::{self, Recall},
    transfer::Kind,
    search::Search,
    search_overlay,
    settings_page::{self, SettingsPage},
    sketch::Sketcher,
    toolbar::{self, Toolbar},
    tray::{self, Tray},
    image_pick::ImagePick,
    user_page::{self, UserPages},
    spotlight::{self, Here, Spotlight},
    tree_view::TreeView,
};

pub struct BoardPage {
    /// 右上角的工具条：只画搜索框、聚焦、树状图的按钮，状态在下面三项。
    pub bar: Bar,
    /// 搜索框里的字和结果。
    pub search: Search,
    /// 聚焦和树状图的临时位置：都按当前空间（`Self::here`，相机路径）的坐标排，每帧按它取后台结果。
    pub spot: Spotlight,
    pub tree: TreeView,
    /// 顶部的面包屑（进了哪些框）。
    pub crumbs: Crumbs,
    /// 建议关系线上的悬停按钮。
    pub edges: EdgeBar,
    /// 提议按钮（和建议线的按钮同一层）。
    pub props: ProposalBar,
    /// 选中物上方的两级浮条（颜色、卡面……），也在建议线按钮那一层；预览它指着的选项也归它。
    pub float: FloatBar,
    /// 右键菜单（指针处，只放操作）。
    pub menu: BoardMenu,
    /// 浮条"⋯ › 连线"之后：连线的起点（实例）；点第二张卡连上，Esc 取消。
    pub linking: Option<Id>,
    /// 浮条、右键菜单点出来的操作，这一帧末尾（intents）做：（操作，要改的实例，单选的那个）。
    pub todo: Vec<(crate::board_act::Act, Vec<Id>, Option<Id>)>,
    /// 白板上各层 kb-ui 共用的一份状态（一帧一个 Ui，含命中表）。
    pub ui: UiState,
    /// 白板底部的工具条和正在画的一笔。
    pub toolbar: Toolbar,
    pub sketch: Sketcher,
    /// 工具条的图片钮开着的选文件框（选完在 intents.rs 放上白板）。
    pub images: ImagePick,
    /// 右键 / 中键拖动平移时上一个鼠标位置。
    pub pan: Option<[f64; 2]>,
    pub gesture: Interact,
    /// 上一帧指针换成了哪个手柄方向的形状（没指着手柄是 None）：变了才告诉窗口。
    handle_icon: Option<[i8; 2]>,
    /// 正在编辑的卡或线上的批注。
    pub editing: Option<Editing>,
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
    /// 录音的波形和时长（后台探测）、放声音的线程。
    pub probe: Probe,
    pub player: Player,
    /// 视图组件的行（后台出数，views.rs）。
    pub views: Views,
    /// 双击 / 回车 / 右键"打开"的聚焦看（卡放大到中间，focus_view.rs）；它的"展开"再开下面的编辑页。
    pub focus: FocusView,
    /// 沉浸编辑页（盖在白板上）。
    pub page: PageView,
    /// 闪卡首页（导航的"闪卡"，recall_page/）：开着时盖住白板露出来的那块，白板不收键盘。
    pub recall: Recall,
    /// 设置页（导航的"设置"，settings_page/）：同闪卡页盖住白板露出来的那块，两者同时只开一个。
    pub settings: SettingsPage,
    /// 主页和别的自建页面（导航的"主页"，user_page/）：同闪卡页盖住白板露出来的那块。
    pub home: UserPages,
    /// 日程页（导航的"日程"，plan_page/）：同主页盖住白板露出来的那块。
    pub plan: PlanPage,
    /// 收集盒页（导航的"收集盒"，inbox_page/）：同闪卡页盖住白板露出来的那块，三者同时只开一个。页没开也数待整理几张（聊天面板的黄点）。
    pub inbox: InboxPage,
    /// 目录 + 卡片流页（面包屑右端的钮，list_page/）：同上盖住白板露出来的那块。
    pub list: ListPage,
    /// 白板托盘（按 I / 点对话栏"n 条待整理"，tray.rs）：底部升起，拖卡上白板。
    pub tray: Tray,
    /// 阅读（导航的"阅读"，read_page/）：书架同收集盒盖住白板露出来的那块；打开一本书沉浸，一半时右边露出这块白板。
    pub read: ReadPage,
}

impl BoardPage {
    pub fn new(notice: Option<String>, read: ReadPage) -> Self {
        let mut bar = Bar::default();
        bar.notice = notice.map(|n| (n, Instant::now()));
        BoardPage {
            bar,
            search: Search::default(),
            spot: Spotlight::default(),
            tree: TreeView::default(),
            crumbs: Crumbs::default(),
            edges: EdgeBar::default(),
            props: ProposalBar::default(),
            float: FloatBar::default(),
            menu: BoardMenu::default(),
            linking: None,
            todo: Vec::new(),
            ui: UiState::default(),
            goto: None,
            toolbar: Toolbar::default(),
            images: ImagePick::default(),
            sketch: Sketcher::default(),
            pan: None,
            gesture: Interact::new(),
            handle_icon: None,
            editing: None,
            pressure: 1.0,
            dropped: Vec::new(),
            hover: Vec::new(),
            new_paper: false,
            zen_fold: None,
            probe: Probe::default(),
            player: Player::default(),
            views: Views::default(),
            focus: FocusView::default(),
            page: PageView::default(),
            recall: Recall::default(),
            settings: SettingsPage::default(),
            home: UserPages::default(),
            plan: PlanPage::default(),
            inbox: InboxPage::default(),
            list: ListPage::default(),
            tray: Tray::default(),
            read,
        }
    }

    /// 白板的当前空间（相机路径，唯一来源）和 `[space]` 设置：聚焦的临时位置按它的坐标排（spotlight.rs）。
    pub fn here(cx: &Cx) -> Here {
        (cx.live.as_ref().and_then(|l| l.stage.camera.here()), cx.space)
    }

    /// 有别的页盖着白板（闪卡、设置、主页、日程、收集盒、阅读）。
    pub fn covers(&self) -> bool {
        self.recall.open || self.settings.open || self.home.open || self.plan.open || self.inbox.open || self.list.open || self.read.open
    }

    /// 悬着的文件松手会进收集盒时有几个（蒙层要出）；沉浸编辑页开着时它们插进纸里，不出。
    fn hover_imports(&self) -> Option<usize> {
        (!self.page.zen() && !self.hover.is_empty() && crate::drop_in::imports(&self.hover, self.covers())).then_some(self.hover.len())
    }

    /// 树状图里每个实例画在哪（相机进出框按画出来的位置换坐标系，camera.rs）。
    pub fn shown(&self, here: Option<Id>) -> crate::camera::Shown<'_> {
        self.tree.view(here).map(|f| &f.at)
    }

    /// 命令线程发来的设置（开机、设置页改完）：设置页显示它，白板的笔换成默认笔和颜色。
    fn look(&mut self, s: &crate::settings::Settings) {
        self.settings.set_look(&s.look);
        self.sketch.brush.clone_from(&s.look.pen.brush);
        self.sketch.color = s.look.pen.color();
        self.recall.reveal = recall_page::Reveal::named(&s.look.reveal);
    }

    /// 白板露出来的那块（layers.rs `board_area`：导航条下面、聊天面板右边），屏幕物理像素。窗口建好之前是空的。
    fn open_area(&self, cx: &Cx) -> kb_scene::draw::Rect {
        let Some(l) = cx.live.as_ref() else { return [0.0; 4] };
        let v = &l.stage.view;
        layers::board_area(cx.theme, cx.chat.folded, [v.size[0] as f32, v.size[1] as f32], v.dpr as f32)
    }

    /// 白板左边此刻被盖住的宽度（物理像素）：聊天面板展开时到它的右边，收起时为 0。
    pub fn side_width(&self, cx: &Cx) -> f64 {
        self.open_area(cx)[0] as f64
    }

    /// 白板露出来的那块，屏幕物理像素 [x0, y0, x1, y1]：飞相机按它取景。
    pub fn board_area(&self, cx: &Cx) -> [f64; 4] {
        self.open_area(cx).map(f64::from)
    }

    /// 阅读页右边的白板对到这张卡：镜头跳过去（不留选中），一半时再挪到右半边的中间。
    fn show_beside(&mut self, cx: &mut Cx, node: Id) {
        self.jump(cx, node);
        self.gesture.selected.clear();
        let shift = self.read.half().then(|| f64::from(cx.theme.ui.read.split) / 2.0);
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
        match event {
            // 闪卡页开着：白板的快捷键都不管；Esc 从卡包退回首页。
            WindowEvent::KeyboardInput { event, .. } if self.recall.open => {
                if event.state == ElementState::Pressed && event.logical_key == Key::Named(NamedKey::Escape) && !l.egui.ctx().egui_wants_keyboard_input() {
                    // 复习页开着：Esc 回到进来的那页；否则从卡包退回首页。
                    if self.recall.studying() {
                        self.recall.leave_study();
                    } else {
                        self.recall.inside = None;
                    }
                }
            }
            // 设置页、收集盒页开着：白板的快捷键都不管（页上只有点按和密钥框）。
            WindowEvent::KeyboardInput { .. } if self.settings.open || self.inbox.open || self.read.open => {}
            // 自建页面开着：白板的快捷键都不管，只留撤销 / 重做（挪块、加块都能撤）。
            WindowEvent::KeyboardInput { event, .. } if (self.home.open || self.plan.open) && !self.page.zen() => {
                if event.state == ElementState::Pressed && !l.egui.ctx().egui_wants_keyboard_input()
                    && let Key::Character(c) = &event.logical_key
                {
                    match (c.to_ascii_lowercase().as_str(), l.ctrl, l.shift) {
                        ("z", true, false) => _ = cx.out.send(Request::Undo),
                        ("z", true, true) | ("y", true, _) => _ = cx.out.send(Request::Redo),
                        _ => {}
                    }
                }
            }
            // 沉浸编辑页上 Ctrl+V：字由 egui 贴（page_keys.rs），剪贴板里的图片、文件交命令线程读，回来插进这张纸（drop_in.rs）。
            WindowEvent::KeyboardInput { event, .. }
                if self.page.zen() && event.state == ElementState::Pressed && l.ctrl && !l.shift && matches!(&event.logical_key, Key::Character(c) if c.eq_ignore_ascii_case("v")) =>
            {
                cx.out.send(Request::Paste);
            }
            // 正在页上打字：键盘全归编辑页（egui 那一趟交给 page_keys.rs），白板的快捷键一个都不管。
            WindowEvent::KeyboardInput { event, .. } if event.state == ElementState::Pressed && !l.egui.ctx().egui_wants_keyboard_input() && !self.page.typing() && !self.focus.typing() => {
                if event.logical_key == Key::Named(NamedKey::Escape) {
                    self.escape(cx);
                    return false;
                }
                // 沉浸编辑页、聚焦看开着：白板退下了（或盖着罩子），它的快捷键不管。
                let zen = self.page.zen() || self.focus.active();
                // Delete / Backspace：删选中的卡和区域（浮条"⋯ › 删除"同一件事）。编辑、聚焦、树状图时不删。
                if matches!(event.logical_key, Key::Named(NamedKey::Delete | NamedKey::Backspace)) {
                    if !zen && self.editing.is_none() && !self.spot.active() && !self.tree.on {
                        self.delete_selected(cx);
                    }
                    return false;
                }
                if event.logical_key == Key::Named(NamedKey::Enter) {
                    if !zen && self.editing.is_none() && !self.tree.on {
                        self.open_selected(cx);
                    }
                    return false;
                }
                let Key::Character(c) = &event.logical_key else { return false };
                match (c.to_ascii_lowercase().as_str(), l.ctrl, l.shift) {
                    ("n", true, _) if l.alt => self.new_paper = true,
                    ("z", true, false) => _ = cx.out.send(Request::Undo),
                    ("z", true, true) | ("y", true, _) => _ = cx.out.send(Request::Redo),
                    _ if zen => return false,
                    ("f" | "k", true, _) => self.search.show(),
                    ("l", true, _) => self.arrange(cx),
                    ("v", true, _) => _ = cx.out.send(Request::Paste),
                    ("f", false, _) => self.toggle_focus(cx),
                    ("n", false, _) if !l.alt => self.new_sticky(cx),
                    ("i", false, _) => self.tray.toggle(),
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
                let over_input = l.egui.ctx().is_pointer_over_egui();
                match (button, state) {
                    (MouseButton::Left, ElementState::Pressed) if !consumed && !over_input && !on_ui => {
                        // 点到输入框外面：先保存当前编辑，再照常处理这一下点击。
                        self.finish_edit(cx);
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
            WindowEvent::MouseWheel { delta, .. } if !consumed && !on_ui => {
                let notches = match delta {
                    MouseScrollDelta::LineDelta(_, y) => *y as f64,
                    MouseScrollDelta::PixelDelta(p) => p.y / 120.0,
                };
                let v = &theme.view;
                let at = l.cursor.unwrap_or([l.stage.view.size[0] / 2.0, l.stage.view.size[1] / 2.0]);
                l.stage.camera.cancel();
                l.stage.view.zoom_at(at, (notches * v.wheel).exp(), [v.zoom_min, v.zoom_max]);
            }
            _ => {}
        }
        true
    }

    /// 指着手柄（或正拖着）时指针换成那个方向的双箭头（ui-redesign.md「白板编辑规矩」手柄）；离开还原。变了才设。
    fn cursor_icon(&mut self, l: &crate::window::Live, grab: Option<crate::interact::Grab>, theme: &kb_theme::Theme) {
        use winit::window::CursorIcon;
        let h = self.gesture.handle(grab, l.cursor, &theme.edit, l.stage.view.dpr as f32);
        if h == self.handle_icon {
            return;
        }
        self.handle_icon = h;
        l.window.set_cursor(match h {
            Some([-1, -1] | [1, 1]) => CursorIcon::NwseResize,
            Some([1, -1] | [-1, 1]) => CursorIcon::NeswResize,
            Some([_, 0]) => CursorIcon::EwResize,
            Some(_) => CursorIcon::NsResize,
            None => CursorIcon::Default,
        });
    }

    /// 键盘 - / +：以窗口中心缩放一下（`[view] key`），和滚轮共用上下限。
    fn zoom_key(&mut self, cx: &mut Cx, dir: f64) {
        let Some(l) = cx.live.as_deref_mut() else { return };
        let v = &cx.theme.view;
        let at = [l.stage.view.size[0] / 2.0, l.stage.view.size[1] / 2.0];
        l.stage.camera.cancel();
        l.stage.view.zoom_at(at, (dir * v.key).exp(), [v.zoom_min, v.zoom_max]);
    }

    /// 命令线程的回复。预览偏移（settle）留到白板真画上新快照为止，在 frame 里清（缓存在后台重建，晚几帧）。
    fn reply(&mut self, cx: &mut Cx, reply: Reply) {
        match reply {
            Reply::Created(Some(inst)) => {
                self.start_edit(cx, inst);
                // 新卡片的标题留空让用户直接写（命令层不接受空标题，所以先放了占位名；保存时空标题 = 不改名）。
                if let Some(Editing::Card(e)) = self.editing.as_mut() {
                    e.title.clear();
                }
            }
            Reply::Pasted(files) => self.drop_files(cx, files, false),
            Reply::Opened { settings, .. } => {
                self.sketch.pen = settings.pen.clone();
                self.look(&settings);
            }
            Reply::Look(settings) => self.look(&settings),
            Reply::Transfer(Kind::Import, phase) => self.inbox.import = phase,
            Reply::Transfer(Kind::Export, phase) => self.settings.export.phase = phase,
            Reply::Found(q, hits, chats) => self.search.found(q, hits, chats, cx.snap, cx.theme),
            Reply::Read(name, v) => {
                self.recall.reply(name, &v);
                self.inbox.reply(name, &v);
                self.read.reply(name, &v);
            }
            // 调色盘跳过了手写的、解析不了的覆盖：一句安静的状态告诉用户这几张没改。
            Reply::Restyled { skipped } if skipped > 0 => self.bar.notice = Some((format!("{skipped} 张卡的样式是手写的，没有改"), Instant::now())),
            Reply::Rewrote { node, ok } => {
                self.page.rewrote(node, ok);
                self.focus.rewrote(node, ok);
            }
            Reply::Drafted(Some(node)) => self.page.open(node, Origin::Inbox),
            Reply::Sessions(..) | Reply::Proposals(_) | Reply::Turn { .. } | Reply::Ai(_) | Reply::Canvas { .. } | Reply::Component { .. } => unreachable!("聊天的回复外壳已经收进聊天面板（window.rs）"),
            Reply::Restyled { .. } | Reply::Created(None) | Reply::Drafted(None) | Reply::Done | Reply::Stats { .. } => {}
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

    fn quit(&mut self) -> Vec<Request> {
        let mut out = self.page.quit();
        out.append(&mut self.focus.quit());
        out
    }

    /// 搜索叫出整窗搜索浮层；闪卡、设置、收集盒盖住白板露出来的那块（同时只开一个）；＋ 开一张沉浸空白纸。
    /// 切到白板页面（导航上别的行）收起这三页。
    fn open(&mut self, what: Opens) -> bool {
        // 盖在白板上的几页同时只开一个：去哪一页（或回白板）先把别的都收起，搜索、＋只是动作，不动它们。
        if what.is_place() {
            self.drop_targets();
            self.focus.close();
            self.recall.close();
            self.settings.close();
            self.home.close();
            self.plan.close();
            self.inbox.close();
            self.list.close();
            self.read.close();
        }
        match what {
            Opens::Page(_) => {}
            Opens::Home => self.home.show_home(),
            Opens::Plan => self.plan.show(),
            Opens::Cards => self.recall.show(),
            Opens::Settings => self.settings.show(),
            Opens::Inbox => self.inbox.show(),
            Opens::Read => self.read.show(),
            Opens::Search => self.search.show(),
            Opens::New => self.new_paper = true,
            Opens::Jump(_) | Opens::Focus(_) => self.goto = Some(what),
        }
        true
    }

    fn frame(&mut self, cx: &mut Cx) {
        if let Some(goto) = self.goto.take() {
            match goto {
                Opens::Jump(node) => self.jump(cx, node),
                Opens::Focus(region) => self.focus_region(cx, region),
                _ => {}
            }
        }
        if !self.dropped.is_empty() {
            let files = std::mem::take(&mut self.dropped);
            self.drop_files(cx, files, true);
        }
        // 沉浸编辑页开着：聊天面板先收起（左下角的圆钮还在，点了照常叫出来），关上时还原。
        // 闪卡复习页、阅读页同样沉浸（restyle-v3.md P12c、S7）：导航退下、聊天收起。
        let zen = self.page.zen() || self.recall.studying() || self.read.zen();
        match (zen, self.zen_fold) {
            (true, None) => self.zen_fold = Some(std::mem::replace(&mut cx.chat.folded, true)),
            (false, Some(folded)) => {
                cx.chat.folded = folded;
                self.zen_fold = None;
            }
            _ => {}
        }
        let area = self.open_area(cx);
        let side = area[0];
        let (covers, drop_n) = (self.covers(), self.hover_imports());
        let (theme, snap) = (cx.theme, cx.snap);
        let Some(l) = cx.live.as_deref_mut() else { return };
        let now = l.start.elapsed().as_secs_f64();
        let reduced = crate::os_motion::reduced();
        // 相机飞一步（到了就进框）；工具条按飞完的当前空间取后台结果。
        l.stage.begin(self.shown(l.stage.camera.here()), now, reduced);
        let here = l.stage.camera.here();
        self.spot.poll(here);
        self.tree.sync(snap, theme, (here, cx.space));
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
        self.views.tick(snap, cx.cmd, theme, &cx.chat.pending, move || w.request_redraw());
        let today = self.views.today();
        // 正在放的录音放到哪：按探测到的时长折成 0–1（还没探测好就不画小点）。
        let track = self.player.now();
        let playing = track.as_ref().and_then(|t| self.probe.shapes().get(&t.src).map(|s| (&*t.src, t.pos.as_secs_f32() / s.secs)));
        // 小点按波形的点一格一格走：下次重画排在它走到下一格的时候（不是每帧轮询）。
        let hop = track.as_ref().filter(|t| !t.paused).and_then(|t| self.probe.shapes().get(&t.src)).map(|s| Duration::from_secs_f32(s.secs / theme.wave.points));
        // 拖动预览：祖先也选中的卡跟着框走，不再自己加一次位移（和松手时 ops::lifted 同一份规则）。
        let lifting = self.gesture.drag_offset(&l.stage.view).map(|d| (l.stage.board.drawn().map_or_else(|| self.gesture.selected.clone(), |c| crate::ops::lifted(&c.snap, &self.gesture.selected)), d));
        // 改大小：那张卡按预览尺寸画、中心按偏移挪（松手后等快照时也是）；手柄、对齐线、小签、框选框是编辑记号。
        let grab = crate::canvas::grab(theme, snap, &l.stage.board, &l.stage.view, &self.gesture.selected).filter(|_| self.editing.is_none() && !self.tree.on && !self.sketch.active());
        self.cursor_icon(l, grab, theme);
        let marks = self.gesture.marks(&l.stage.view, grab, l.cursor);
        let sizing = self.gesture.sizing(&l.stage.view);
        let ui = Ui {
            cursor,
            selected: &self.gesture.selected,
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
            link: self.gesture.link().or_else(|| self.linking_preview(l, cursor)),
            bend: self.gesture.bend(&l.stage.view),
            note_edit: match &self.editing {
                Some(Editing::Note(n)) => Some(&n.key),
                _ => None,
            },
            ink: self.sketch.active(),
            focus: spotlight::arranged(&self.spot, &self.tree, here),
            sketch: self.sketch.live.as_ref(),
            proposals: &cx.chat.proposals,
            sound: Sounds { shapes: Some(self.probe.shapes()), playing },
            views: Some(self.views.feeds()),
            lift: self.gesture.row_lift(),
            preview: self.float.preview(),
            hidden: self.focus.hidden(),
        };
        // 白板报的进入 / 退出：换坐标系（下一帧画面不动）。
        let frame = l.stage.draw(snap, theme, &ui, self.shown(here), now);
        let input = l.uin.take();
        let dpr = l.stage.view.dpr as f32;
        let win = [l.stage.view.size[0] as f32, l.stage.view.size[1] as f32];
        let pass = Pass { theme, input: &input, dpr, now, reduced, win, search: self.search.open.then_some(&self.search), zen };
        // 浮条不出的时候：正在编辑卡片（输入框在卡上）、手势进行中（拖动、框选、拖线），树状图和聚焦（只读的临时排布）。
        let none = HashSet::new();
        let paintable = self.editing.is_none() && !self.gesture.busy() && ui.focus.is_none() && !self.focus.active();
        let picked = if paintable { &self.gesture.selected } else { &none };
        // kb-ui 这一帧：从下往上摆。线上的按钮（按这一帧画出来的线放）、提议框的按钮、浮条 → 手绘工具 → 面包屑、工具条、聊天栏；右键菜单盖在它们上面。
        let (board, view, path) = (&l.stage.board, &l.stage.view, l.stage.camera.path());
        let tools = Tools { spot: &self.spot };
        let ai_info = cx.chat.ai.clone();
        // 工具条上方那行"区域名 · n 张"：白板露出来那块的正中落在哪块展开的区域。
        let far = board.lod() != kb_theme::Lod::Card;
        let note = self.toolbar.note(snap, board.index().region_at([(area[0] + area[2]) / 2.0, (area[1] + area[3]) / 2.0]));
        let pane = &mut *cx.chat;
        let page_zen = self.page.zen();
        let Self { edges, props, float, menu, toolbar, sketch, bar, crumbs, ui: st, page, .. } = self;
        let mut page_busy = false;
        let mut recall_busy = false;
        let mut home_busy = false;
        let recall = &mut self.recall;
        let home = &mut self.home;
        let plan = &mut self.plan;
        let plan_in = plan_page::In { theme, snap, area, input: &input, dpr, feeds: self.views.feeds(), cfg: &cx.cmd.page, today: &today, now, reduced };
        let home_in = user_page::In { theme, snap, area, input: &input, dpr, feeds: self.views.feeds(), cfg: &cx.cmd.page, today: &today, now, reduced };
        let unix = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |t| t.as_secs() as i64);
        let recall_in = recall_page::In { theme, area, win, input: &input, pointer, dpr, now, unix, rev: snap.rev };
        let inbox = &mut self.inbox;
        let mut inbox_busy = false;
        let inbox_in = inbox_page::In { theme, area, pointer, dpr, now, unix, snap };
        let list_page = &mut self.list;
        let list_in = list_page::In { theme, area, pointer, dpr, snap };
        let tray = &mut self.tray;
        let mut tray_busy = false;
        let mut covered = false;
        let tray_in = tray::In { theme, area, input: &input, dpr, now, unix, reduced, snap };
        let read = &mut self.read;
        let mut read_busy = false;
        let read_in = read_page::In { theme, snap, area, win, input: &input, dpr, now, reduced, root: l.surface.root.as_deref() };
        let settings = &mut self.settings;
        let settings_in = settings_page::In { theme, area, input: &input, dpr, ai: &ai_info };
        let root = l.surface.root.as_deref();
        let focus = &mut self.focus;
        let mut focus_busy = false;
        let focus_in = focus_view::In { theme, snap, area, win, input: &input, root, now, reduced, dpr, card: focus.hidden().and_then(|i| board.index().rect(i)) };
        let (Panels { fields, crumb_names }, mut out) = layers::run(&pass, st, cx.nav, |ui| {
            // 沉浸时、或主页 / 日程 / 闪卡 / 设置 / 收集盒盖住白板时，白板自己的按钮、浮条、工具条、面包屑、张数都退下（桌面盖着，也不该再接指针）。
            covered = zen || covers;
            if !covered {
                ui.layer(LINES, |ui| {
                    edges.frame(ui, theme, board, pointer, dpr);
                    props.frame(ui, theme, board, dpr);
                    float.frame(ui, &float_bar::In { theme, board, snap, selected: picked, d: dpr, side, win, pointer });
                });
                ui.layer(layers::MENU, |ui| menu.frame(ui, theme, dpr, [side, 0.0, win[0], win[1]]));
                // 托盘升起时底部工具条和它的小签退下。
                if !tray.open {
                    ui.layer(INK, |ui| toolbar.frame(ui, &toolbar::In { theme, area, d: dpr, sk: sketch, selected: !picked.is_empty(), far, note: note.as_deref() }));
                }
                tray_busy = ui.layer(layers::TRAY, |ui| tray.frame(ui, inbox, &tray_in));
            }
            if recall.open {
                recall_busy = ui.layer(layers::RECALL, |ui| recall.frame(ui, &recall_in));
            }
            if settings.open {
                ui.layer(layers::SETTINGS, |ui| settings.frame(ui, &settings_in));
            }
            if home.open {
                home_busy = ui.layer(layers::USER_PAGE, |ui| home.frame(ui, &home_in));
            }
            if plan.open {
                home_busy |= ui.layer(layers::USER_PAGE, |ui| plan.frame(ui, &plan_in));
            }
            if inbox.open {
                inbox_busy = ui.layer(layers::INBOX, |ui| inbox.frame(ui, &inbox_in));
            }
            if list_page.open {
                ui.layer(layers::LIST, |ui| list_page.frame(ui, &list_in));
            }
            // 聚焦看：沉浸编辑页开着时桌面盖住了，不画（关纸时露出来）。
            if !page_zen {
                focus_busy = focus.frame(ui, &focus_in);
            }
            // 书架在收集盒那一格；读书时沉浸，在编辑页那一层（聊天叫出来时仍在它上面）。
            if read.open {
                read_busy = ui.layer(if read.zen() { layers::PAGE } else { layers::INBOX }, |ui| read.frame(ui, &read_in));
            }
            let panels = layers::panels(ui, theme, pane, bar, &tools, crumbs, snap, view, path, covered, |ui| {
                page_busy = page.frame(ui, &page_view::In { theme, snap, win, input: &input, root, now, reduced, dpr, sk: sketch });
            });
            if let Some(n) = drop_n {
                crate::drop_overlay::frame(ui, theme, win, dpr, n);
            }
            panels
        });
        if let Some((node, inst)) = self.focus.handle(&out.events) {
            self.page.open(node, Origin::Card(inst));
        }
        if let Some(it) = self.page.handle(&out.events, theme, &mut self.sketch) {
            crate::intents::page_shell_todo(it);
        }
        self.recall.handle(&out.events);
        for r in self.recall.take_requests() {
            cx.out.send(r);
        }
        self.settings.handle(&out.events, theme, &cx.chat.ai);
        if self.home.open {
            self.home.handle(&out.events, snap);
        }
        for r in self.home.take_requests() {
            cx.out.send(r);
        }
        for (view, nav) in self.home.take_paged() {
            self.views.step(view, nav);
        }
        if let Some(node) = self.home.take_opened() {
            self.page.open(node, Origin::Note);
        }
        if let Some(region) = self.home.take_focus() {
            self.open(Opens::Focus(region));
        }
        if let Some((comp, row, col)) = self.home.take_cell() {
            self.editing = sheet_edit::SheetEdit::open(snap, comp, row, col).map(Editing::Sheet);
        }
        if self.plan.open {
            self.plan.handle(&out.events);
        }
        for r in self.plan.take_requests() {
            cx.out.send(r);
        }
        for (view, nav) in self.plan.take_paged() {
            self.views.step(view, nav);
        }
        for (view, goal) in self.plan.take_focus() {
            self.views.set_focus(view, goal);
        }
        if let Some(node) = self.plan.take_opened() {
            self.page.open(node, Origin::Note);
        }
        self.inbox.handle(&out.events);
        self.list.handle(&out.events, snap);
        self.tray.handle(&out.events);
        // 盖住白板的页开着时托盘不出（托盘开着去别的页，回来不该还开着）。
        if covered {
            self.tray.close();
        }
        self.inbox.set_tray(self.tray.open);
        if let Some(r) = self.tray.take_drop(snap, &l.stage.view, l.stage.camera.here()) {
            cx.out.send(r);
        }
        // 页没开时也要数待整理几张：快照换了版本就问一次（开着时重取整份）。
        self.inbox.sync(snap.rev);
        for r in self.inbox.take_requests() {
            cx.out.send(r);
        }
        self.read.handle(&out.events, snap);
        for r in self.read.take_requests() {
            cx.out.send(r);
        }
        cx.chat.inbox_waiting = self.inbox.waiting > 0;
        cx.chat.inbox_count = (self.inbox.waiting > 0).then_some(self.inbox.waiting as u32);
        cx.open = cx.nav.clicked(&out.events);
        let tool = self.tool_intents(cx.out, &out.events, theme, snap.rev);

        let mut done = false;
        let mut send_key = false;
        let (pane, search, editing, page, focus, recall, settings, home) = (&mut *cx.chat, &mut self.search, &mut self.editing, &mut self.page, &mut self.focus, &mut self.recall, &mut self.settings, &mut self.home);
        let mut typed = (false, None);
        let (egui, again) = l.egui.run(&l.window, |ctx| {
            // 编辑页和聚焦看同时只有一边在打字（展开时聚焦看先收掉打字）。
            let (p, f) = (page.keys(ctx, dpr), focus.keys(ctx, dpr));
            typed = (p.0 || f.0, p.1.or(f.1));
            done = match editing.as_mut() {
                Some(Editing::Card(e)) => matches!(edit::show(ctx, e, frame.edit.as_ref(), dpr), edit::Outcome::Done),
                Some(Editing::Note(n)) => matches!(note_edit::show(ctx, n, &l.stage.board, theme, l.stage.view.zoom as f32, dpr), edit::Outcome::Done),
                Some(Editing::Sheet(s)) => matches!(sheet_edit::show(ctx, s, if home.open { home.pills() } else { l.stage.board.pills() }, theme, dpr), edit::Outcome::Done),
                None => false,
            };
            send_key = pane.fields(ctx, &fields, theme, dpr);
            // 闪卡页开着时它自己的搜卡框也要画（egui 的字画在 kb-ui 上面）。
            if recall.open {
                recall_page::search_field(ctx, recall, theme, dpr);
                recall_page::study_input(ctx, recall, theme, dpr);
            }
            if home.open {
                home.field(ctx, theme, dpr);
            }
            settings.key_field(ctx, theme, dpr, pane.ai.key_tail.as_deref());
            search_overlay::field(ctx, search, theme, win, dpr);
        });
        for r in self.settings.take_requests().into_iter().chain(self.home.take_requests()) {
            cx.out.send(r);
        }
        let mut list = frame.list;
        list.items.append(&mut out.list.items);
        l.surface.present(&list, egui);
        l.stage.keep(list);
        // 编辑页的写回先发，撤销 / 重做跟在后面（撤的是刚写回的那次）。
        for r in self.page.take_requests().into_iter().chain(self.focus.take_requests()) {
            cx.out.send(r);
        }
        match typed.1 {
            Some(End::Undo) => _ = cx.out.send(Request::Undo),
            Some(End::Redo) => _ = cx.out.send(Request::Redo),
            _ => {}
        }
        let save = self.page.wake(theme, now).into_iter().chain(self.focus.wake(theme, now)).min();
        l.next_repaint = [again, hop, save].into_iter().flatten().min().map(|d| Instant::now() + d);
        // 预览、聚焦在后台算着时也继续画，算好那帧换上。
        // 收集盒里点了一块白板：关掉这一页、导航亮回"白板"、镜头跳到它；点了一张卡：沉浸打开。
        if let Some(node) = self.inbox.jump.take() {
            self.inbox.close();
            if let Some(row) = cx.nav.rows.iter().position(|r| r.name == "白板") {
                cx.nav.current = row;
            }
            self.jump(cx, node);
        }
        // 托盘右上的小圆钮：去收集盒页（导航亮收集盒）。
        if std::mem::take(&mut self.tray.to_page) {
            self.tray.close();
            if let Some(row) = cx.nav.rows.iter().position(|r| matches!(r.opens, Opens::Inbox)) {
                cx.nav.current = row;
            }
            self.open(Opens::Inbox);
        }
        if let Some(i) = self.list.opened.take().and_then(|i| snap.instance(i)) {
            self.page.open(i.node, Origin::Card(i.id));
        }
        if let Some(node) = self.inbox.opened.take() {
            self.page.open(node, Origin::Inbox);
        }
        // 收集盒里点了读书白板：打开这本书的阅读页。阅读页要白板对到哪张卡（读书白板的第一张、刚摘上去的那张）就对过去。
        if let Some(book) = self.inbox.book.take() {
            self.inbox.close();
            if let Some(row) = cx.nav.rows.iter().position(|r| matches!(r.opens, Opens::Read)) {
                cx.nav.current = row;
            }
            self.read.open_book(snap, book);
        }
        let drawn = cx.live.as_ref().and_then(|l| l.stage.board.drawn()).map(|c| c.snap.clone());
        if let Some(node) = self.read.board.take().or_else(|| drawn.and_then(|s| self.read.take_placed(&s))) {
            self.show_beside(cx, node);
        }
        let Some(l) = cx.live.as_deref_mut() else { return };
        if frame.animating || page_busy || focus_busy || recall_busy || home_busy || inbox_busy || tray_busy || read_busy || typed.0 || l.stage.camera.flying() || out.animating || self.spot.busy() || self.tree.busy() || again.is_some_and(|d| d.is_zero()) {
            l.window.request_redraw();
        }
        // 换了空间（进出框）：输入框的位置属于旧空间，保存并结束。
        let left = matches!(&self.editing, Some(Editing::Card(e)) if e.space != l.stage.camera.here());
        if done || left {
            self.finish_edit(cx);
        }
        self.intents(cx, &out, send_key, crumb_names.len(), tool);
    }
}
