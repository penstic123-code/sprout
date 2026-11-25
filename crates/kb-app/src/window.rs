//! 窗口和事件：滚轮以鼠标为中心缩放，右键 / 中键拖动平移，左键手势交给 interact（选中、拖动、框选、双击），
//! 键盘撤销重做、卡片编辑；鼠标位置给白板做悬停；主题文件变了就重新加载。
//! 静止时不刷新：只有输入、主题变化、数据更新、白板还有过渡在跑、或输入框要闪光标时才画下一帧。
//! 写入一律发给命令线程（ops.rs），这里不等结果：拖动松手后卡片按预览位置画着，直到那次写入的快照回来。
//! 左边的聊天栏（chat/）用 kb-ui 画，叠在白板上；落在聊天栏上的鼠标不给白板。AI 每来一个事件就叫醒一次（`Changed::Ai`），重画时取走。
//! 右上角的工具条（board_bar.rs）：搜索、聚焦。快捷键：F 聚焦选中的卡，Esc 返回上一层聚焦（没在聚焦就飞出一层框），Ctrl+F 搜索，Ctrl+L 整理当前空间的布局。
//! 进出框、面包屑：camera.rs 管路径和换坐标系，crumbs.rs 画顶部的路径；双击框飞进去，拖到框上松手 = 拖进框。

use std::{
    collections::HashSet,
    path::PathBuf,
    sync::Arc,
    time::{Duration, Instant},
};

use kb_command::Engine;
use kb_domain::{Id, Snapshot};
use kb_scene::{Board, Ui, Viewport, cull::Cull, edge_hit::EdgeKey};
use kb_store::Feed;
use kb_theme::Theme;
use winit::{
    application::ApplicationHandler,
    dpi::LogicalSize,
    event::{ElementState, MouseButton, MouseScrollDelta, WindowEvent},
    event_loop::{ActiveEventLoop, ControlFlow, EventLoop, EventLoopProxy},
    keyboard::{Key, NamedKey},
    window::{Window, WindowId},
};

use crate::{
    board_bar::{self, Bar},
    camera::Camera,
    crumbs::Crumbs,
    edge_bar::{self, EdgeBar},
    paint_bar::PaintBar,
    proposal_bar::ProposalBar,
    chat::{ChatPane, Intent},
    edit::{self, Edit, Editing},
    ink_bar::{self, InkBar},
    sketch::{Done, Sketcher},
    egui_layer::Egui,
    interact::{Action, Interact},
    background::Latest,
    note_edit::{self, NoteEdit},
    ops::{Ops, Reply, Request},
    surface::Surface,
    themes::Files,
    ui_input::UiInput,
};

/// 后台线程发来的事件。
enum Changed {
    Theme,
    /// 知识库发布了新快照。
    Data,
    /// 命令线程做完了一个请求（快照已经发布）。
    Applied(Reply),
    /// AI 一轮里来了新事件：醒来重画时取走。
    Ai,
}

/// engine 是 None（假数据）时只能看、能选、能拖着玩，不写库。
pub fn run(feed: Arc<Feed>, engine: Option<(Arc<Engine>, PathBuf)>, files: Files, close_after: Option<f64>, notice: Option<String>) {
    let el = EventLoop::<Changed>::with_user_event().build().expect("事件循环");
    let proxy = el.create_proxy();
    let data = proxy.clone();
    feed.subscribe(move || {
        let _ = data.send_event(Changed::Data);
    });
    let snap = feed.load_full();
    let theme = files.load().unwrap_or_else(|e| {
        eprintln!("主题有错，用内置主题: {e}");
        kb_theme::load(&[]).expect("内置主题")
    });
    let links = crate::chat::links::Links::new(engine.as_ref().map(|(_, f)| f.as_path()));
    let folder = engine.as_ref().map(|(_, f)| f.clone());
    // 白板的 `[space]` 设置：和命令层同一份，打开时读一次（改了要重开，design/space-build.md「框的几何」）。
    let space = engine.as_ref().map_or_else(crate::vault::default_space, |(e, _)| crate::vault::space(e.settings()));
    let ops = engine.map(|(e, folder)| {
        let (p, w) = (proxy.clone(), proxy.clone());
        Ops::spawn(
            e,
            folder,
            move |r| {
                let _ = p.send_event(Changed::Applied(r));
            },
            Arc::new(move || {
                let _ = w.send_event(Changed::Ai);
            }),
        )
    });
    let close_at = close_after.map(|s| Instant::now() + Duration::from_secs_f64(s));
    let mut app = App { feed, snap, folder, files, theme, space, proxy, close_at, ops, pending: 0, settle: None, live: None, pane: ChatPane { links, ..ChatPane::default() }, bar: Bar::default(), crumbs: Crumbs::default(), edges: EdgeBar::default(), props: ProposalBar::default(), paint: PaintBar::default(), proposals: Vec::new(), ink: InkBar::default(), sketch: Sketcher::default() };
    app.bar.notice = notice.map(|n| (n, Instant::now()));
    // 打开时读最近的会话、准备 AI（命令线程上做）。
    app.send(Request::Open(None));
    el.run_app(&mut app).expect("运行失败");
    // 收尾顺序：先停正在跑的 AI 一轮，再让命令线程做完手上的写入、退出（Ops 的 drop 等它，知识库随之关掉）。
    app.pane.turn = None;
    app.ops = None;
}

struct App {
    feed: Arc<Feed>,
    snap: Arc<Snapshot>,
    /// 知识库文件夹（卡片上的图从这里读）；假数据时没有。
    folder: Option<PathBuf>,
    files: Files,
    theme: Theme,
    space: kb_scene::space::Config,
    proxy: EventLoopProxy<Changed>,
    close_at: Option<Instant>,
    ops: Option<Ops>,
    /// 发出还没做完的请求数。不为零时不换快照（等 Applied 一起换），免得预览偏移和新位置叠加一帧。
    pending: usize,
    /// 拖动松手后、move 的快照回来前，这些卡按这个偏移画（乐观的临时状态）。
    settle: Option<(HashSet<Id>, [f64; 2])>,
    live: Option<Live>,
    pane: ChatPane,
    bar: Bar,
    /// 顶部的面包屑（进了哪些框）。
    crumbs: Crumbs,
    /// 上一帧白板的当前空间：换了空间就退出聚焦（聚焦的临时位置是旧空间的坐标）。
    /// 建议关系线上的悬停按钮。
    edges: EdgeBar,
    /// 提议按钮（和建议线的按钮同一份 kb-ui 状态，见 edges）。
    props: ProposalBar,
    /// 选区下方的调色盘（纸色、皮肤），画在建议线按钮那一份 kb-ui 状态里。
    paint: PaintBar,
    /// 整理会话里还没点的提议：命令线程每次改完从库里读回来，白板的虚线框和聊天栏的按钮都读这一份。
    proposals: Vec<kb_scene::ui::Proposed>,
    /// 左下角的手绘工具和正在画的一笔。
    ink: InkBar,
    sketch: Sketcher,
}

struct Live {
    window: Arc<Window>,
    surface: Surface,
    board: Board,
    /// 白板正在画的那份缓存（快照和嵌套空间下标一致）：相机换坐标系、找框都按它，不按可能更新的 App::snap。
    shown: Option<Arc<Cull>>,
    /// 进了哪些框、飞相机（camera.rs）；视口是当前空间的局部坐标。
    camera: Camera,
    /// 白板裁剪缓存的后台重建（换级、换层、聚焦、新快照时，一万节点几十毫秒，不能落在一帧里）。
    cull: Latest<Cull>,
    view: Viewport,
    egui: Egui,
    cursor: Option<[f64; 2]>,
    /// 右键 / 中键拖动平移时上一个鼠标位置。
    pan: Option<[f64; 2]>,
    shift: bool,
    ctrl: bool,
    gesture: Interact,
    /// 正在编辑的卡或线上的批注。
    editing: Option<Editing>,
    /// egui 要求的下一次重绘时间（光标闪烁）。
    next_repaint: Option<Instant>,
    start: Instant,
    uin: UiInput,
    /// 触笔的压力 0–1；鼠标没有压力，固定为 1。
    pressure: f64,
}

impl ApplicationHandler<Changed> for App {
    fn resumed(&mut self, el: &ActiveEventLoop) {
        if self.live.is_some() {
            return;
        }
        let attrs = Window::default_attributes().with_title("Knowledge Engine").with_inner_size(LogicalSize::new(1280.0, 800.0));
        let window = Arc::new(el.create_window(attrs).expect("建窗口"));
        let surface = Surface::new(window.clone(), self.folder.clone());
        let [w, h] = surface.size();
        let mut view = Viewport { pan: [0.0, 0.0], zoom: self.theme.view.zoom_start, dpr: window.scale_factor(), size: [w as f64, h as f64] };
        view.center_on(crate::focus::home(&self.snap));
        let proxy = self.proxy.clone();
        kb_theme::watch(self.files.layers.clone(), move || {
            let _ = proxy.send_event(Changed::Theme);
        });
        let board = Board::new(self.space).background();
        self.live = Some(Live {
            cull: Latest::default(),
            egui: Egui::new(&window),
            window,
            surface,
            board,
            shown: None,
            camera: Camera::default(),
            view,
            cursor: None,
            pan: None,
            shift: false,
            ctrl: false,
            gesture: Interact::new(),
            editing: None,
            next_repaint: None,
            start: Instant::now(),
            uin: UiInput::default(),
            pressure: 1.0,
        });
    }

    fn user_event(&mut self, _: &ActiveEventLoop, event: Changed) {
        match event {
            Changed::Theme => {
                self.files.reload(&mut self.theme);
                { let h = self.here(); self.bar.spot.refresh(&self.snap, &self.theme, h) };
            }
            Changed::Data if self.pending == 0 => {
                self.take_snap();
            }
            Changed::Data | Changed::Ai => {}
            // 后台整理主动推来的会话列表：不是哪个请求的回复，不占 pending，也不换快照（数据变了 Changed::Data 会来）。
            Changed::Applied(Reply::Sessions(list, proposals)) => {
                self.pane.sessions = list;
                self.proposals = proposals;
            }
            Changed::Applied(reply) => {
                self.pending -= 1;
                self.take_snap();
                // 预览偏移（settle）留到白板真画上新快照为止，在 redraw 里清（缓存在后台重建，晚几帧）。
                match reply {
                    Reply::Created(Some(inst)) => {
                        self.start_edit(inst);
                        // 新卡片的标题留空让用户直接写（命令层不接受空标题，所以先放了占位名；保存时空标题 = 不改名）。
                        if let Some(Editing::Card(e)) = self.live.as_mut().and_then(|l| l.editing.as_mut()) {
                            e.title.clear();
                        }
                    }
                    Reply::Opened { session, messages, sessions, ai, proposals } => {
                        self.pane.opened(session, &messages, sessions, ai);
                        self.proposals = proposals;
                    }
                    Reply::Proposals(list) => self.proposals = list,
                    Reply::Turn { session, turn, canvas } => self.pane.started(session, turn, canvas),
                    Reply::Ai(info) => self.pane.ai = info,
                    Reply::Found(q, hits) => self.bar.search.found(q, hits),
                    Reply::Canvas { region, rev, snap } => self.pane.previews.loaded(region, rev, snap),
                    Reply::Component { id, rev, comp } => self.pane.previews.loaded_card(id, rev, comp),
                    Reply::Created(None) | Reply::Done | Reply::Sessions(..) => {}
                }
            }
        }
        if let Some(l) = &self.live {
            l.window.request_redraw();
        }
    }

    fn window_event(&mut self, el: &ActiveEventLoop, _: WindowId, event: WindowEvent) {
        let Some(l) = self.live.as_mut() else { return };
        let consumed = l.egui.on_event(&l.window, &event);
        let typing = l.egui.ctx().egui_wants_keyboard_input();
        l.uin.on_event(&event, l.view.dpr as f32, typing, l.shift);
        // 鼠标在聊天栏或工具条上：按下、滚轮、悬停都不给白板。
        let on_chat = l.cursor.is_some_and(|p| self.pane.over(p) || self.bar.over(p) || self.crumbs.over(p) || self.edges.over(p) || self.ink.over(p));
        match event {
            WindowEvent::CloseRequested => el.exit(),
            WindowEvent::Resized(s) => {
                l.surface.resize(s.width, s.height);
                l.view.size = [s.width as f64, s.height as f64];
            }
            WindowEvent::ScaleFactorChanged { scale_factor, .. } => l.view.dpr = scale_factor,
            WindowEvent::ModifiersChanged(m) => {
                l.shift = m.state().shift_key();
                l.ctrl = m.state().control_key();
            }
            WindowEvent::KeyboardInput { event, .. } if event.state == ElementState::Pressed && !l.egui.ctx().egui_wants_keyboard_input() => {
                if event.logical_key == Key::Named(NamedKey::Escape) {
                    self.escape();
                    return;
                }
                let Key::Character(c) = &event.logical_key else { return };
                match (c.to_ascii_lowercase().as_str(), l.ctrl, l.shift) {
                    ("z", true, false) => _ = self.send(Request::Undo),
                    ("z", true, true) | ("y", true, _) => _ = self.send(Request::Redo),
                    ("f", true, _) => self.bar.search.grab = true,
                    ("l", true, _) => self.arrange(),
                    ("f", false, _) => self.toggle_focus(),
                    _ => return,
                }
            }
            WindowEvent::CursorMoved { position, .. } => {
                let p = [position.x, position.y];
                if let Some(prev) = l.pan {
                    l.camera.cancel();
                    l.view.pan = [l.view.pan[0] + p[0] - prev[0], l.view.pan[1] + p[1] - prev[1]];
                    l.pan = Some(p);
                }
                l.cursor = Some(p);
                l.gesture.moved(p, &l.board);
                self.sketch.moved(p, l.pressure, &l.view, &l.board, &self.theme);
            }
            WindowEvent::CursorLeft { .. } => l.cursor = None,
            // 触笔：带压力的话记下来；手绘工具开着时按下、移动、抬起当作左键。
            WindowEvent::Touch(t) if self.sketch.active() && !on_chat => {
                let p = [t.location.x, t.location.y];
                l.pressure = t.force.map_or(1.0, |f| f.normalized());
                l.cursor = Some(p);
                match t.phase {
                    winit::event::TouchPhase::Started => self.press(),
                    winit::event::TouchPhase::Moved => self.sketch.moved(p, l.pressure, &l.view, &l.board, &self.theme),
                    _ => self.release(),
                }
            }
            WindowEvent::MouseInput { state, button, .. } => {
                let over_input = l.egui.ctx().is_pointer_over_egui();
                match (button, state) {
                    (MouseButton::Left, ElementState::Pressed) if !consumed && !over_input && !on_chat => {
                        // 点到输入框外面：先保存当前编辑，再照常处理这一下点击。
                        self.finish_edit();
                        self.press();
                    }
                    (MouseButton::Left, ElementState::Released) => self.release(),
                    (MouseButton::Right | MouseButton::Middle, s) => l.pan = if s == ElementState::Pressed { l.cursor } else { None },
                    _ => return,
                }
            }
            WindowEvent::MouseWheel { delta, .. } if !consumed && !on_chat => {
                let notches = match delta {
                    MouseScrollDelta::LineDelta(_, y) => y as f64,
                    MouseScrollDelta::PixelDelta(p) => p.y / 120.0,
                };
                let v = &self.theme.view;
                let at = l.cursor.unwrap_or([l.view.size[0] / 2.0, l.view.size[1] / 2.0]);
                l.camera.cancel();
                l.view.zoom_at(at, (notches * v.wheel).exp(), [v.zoom_min, v.zoom_max]);
            }
            WindowEvent::MouseWheel { .. } => {}
            WindowEvent::RedrawRequested => {
                self.redraw();
                return;
            }
            _ => {}
        }
        if let Some(l) = &self.live {
            l.window.request_redraw();
        }
    }

    fn about_to_wait(&mut self, el: &ActiveEventLoop) {
        let blink = self.live.as_ref().and_then(|l| l.next_repaint);
        if self.close_at.is_some_and(|t| Instant::now() >= t) {
            return el.exit();
        }
        if let (Some(t), Some(l)) = (blink, &self.live)
            && Instant::now() >= t
        {
            l.window.request_redraw();
        }
        match [self.close_at, blink].into_iter().flatten().min() {
            Some(t) => el.set_control_flow(ControlFlow::WaitUntil(t)),
            None => el.set_control_flow(ControlFlow::Wait),
        }
    }
}

impl App {
    /// 白板的当前空间和 `[space]` 设置：聚焦的临时位置按它的坐标排（spotlight.rs）。
    fn here(&self) -> crate::spotlight::Here {
        (self.live.as_ref().and_then(|l| l.board.space()), self.space)
    }

    /// 发给命令线程；假数据（没有知识库）时什么也不做。返回发出去没有。
    fn send(&mut self, req: Request) -> bool {
        let Some(ops) = &self.ops else { return false };
        ops.send(req);
        self.pending += 1;
        true
    }

    /// 左键按下：交给手势；双击卡片编辑只在卡片级别有效（点和标签太小，没法在上面写字），双击空白处哪一级都能建卡。
    /// 聚焦中只能点这一圈里的卡接着聚焦（不拖、不框选、不建卡：聚焦从不改动保存的位置）。
    fn press(&mut self) {
        let Some(l) = self.live.as_mut() else { return };
        l.camera.cancel();
        let Some(p) = l.cursor else { return };
        let tree = self.bar.tree.on;
        if self.sketch.active() && !self.bar.spot.active() && !tree {
            self.sketch.press(p, l.pressure, &l.view, &l.board, &self.theme);
            return;
        }
        // 关系白板里引用了卡的节点：点它就聚焦那张卡（卡在别的白板上也行，取它的第一个实例）。
        let pf = p.map(|v| v as f32);
        let from_pill = || l.board.pill_at(pf).and_then(|n| self.snap.instances.iter().find(|i| i.node == n)).map(|i| i.id);
        if self.bar.spot.active() {
            if let Some(inst) = l.board.top(pf).or_else(from_pill) {
                l.gesture.selected = [inst].into();
                { let h = self.here(); self.bar.spot.enter(inst, &self.snap, &self.theme, h) };
            }
            return;
        }
        if !tree && l.board.top(pf).is_none()
            && let Some(inst) = from_pill()
        {
            l.gesture.selected = [inst].into();
            { let h = self.here(); self.bar.spot.enter(inst, &self.snap, &self.theme, h) };
            return;
        }
        let action = l.gesture.press(p, l.shift, &l.board, &l.view, Instant::now());
        // 树状图里的位置是临时的：只能点选、双击进框，不拖、不框选、不建卡（和聚焦一样，不改库）。
        if tree {
            l.gesture.hold();
        }
        let card = l.board.lod() == kb_theme::Lod::Card;
        // 双击框（展开的或收起的）= 飞进去，哪一级都行；双击卡片才是编辑。
        let frame = |id: Id| l.shown.as_ref().and_then(|c| c.spaces.at.get(&id).map(|&k| c.spaces.items[k].frame.is_some())).unwrap_or(false);
        match action {
            Some(Action::Create(pos)) if !tree => self.create_at(pos),
            Some(Action::Edit(inst)) if frame(inst) => self.fly_in(inst),
            Some(Action::Edit(inst)) if card && !tree => self.start_edit(inst),
            Some(Action::Note(line)) if card && !tree => {
                if let Some(l) = self.live.as_mut() {
                    let rel = l.board.relation(&line);
                    l.editing = Some(Editing::Note(NoteEdit::new(EdgeKey::of(rel), rel.note.clone())));
                }
            }
            _ => {}
        }
    }

    fn release(&mut self) {
        let Some(l) = self.live.as_mut() else { return };
        l.pressure = 1.0;
        if let Some(done) = self.sketch.release(&self.snap, l.camera.here(), &l.view, &self.theme) {
            match done {
                Done::Select(ids) => l.gesture.selected = ids,
                Done::Draw(args) => _ = self.send(Request::Draw(args)),
                Done::Erase(ids) => _ = self.send(Request::Erase(ids)),
            }
            return;
        }
        match l.gesture.release(l.shift, &l.view) {
            Some(Action::Move(ids, delta)) => {
                // 框和它里面的卡一起选中时只拖框（里面的跟着走），预览和写入用同一份。
                let ids = l.shown.as_ref().map_or(ids.clone(), |c| crate::ops::lifted(&c.snap, &ids));
                let here = l.camera.here();
                let into = self.drop_target(&ids).or(here);
                if self.send(Request::Shift { ids: ids.iter().copied().collect(), delta, here, into }) {
                    self.settle = Some((ids, delta));
                }
            }
            Some(Action::Link(from, at)) => self.link(from, at),
            _ => {}
        }
    }

    /// 从 from 卡的连接点拖线、在 at 松手：松在同一个空间里的另一张卡上才连（跨空间的卡、框都不让连，松手没有任何动静）。
    fn link(&mut self, from: Id, at: [f64; 2]) {
        let Some(l) = self.live.as_ref() else { return };
        let Some(to) = l.board.top(at.map(|v| v as f32)).filter(|t| *t != from) else { return };
        let Some(sp) = l.shown.as_ref().map(|c| &c.spaces) else { return };
        let (Some(&a), Some(&b)) = (sp.at.get(&from), sp.at.get(&to)) else { return };
        if sp.items[a].space == sp.items[b].space && sp.items[b].frame.is_none() {
            let (from, to) = (sp.items[a].node, sp.items[b].node);
            self.send(Request::Connect { from, to, ty: None, note: None });
        }
    }

    /// 保存批注：没改就不发；写空 = 清掉说明。线已经不在画出来的线里（被删了）就丢掉，不把它连回来。
    fn save_note(&mut self, e: NoteEdit) {
        let Some(l) = self.live.as_ref() else { return };
        if !l.board.edge_lines().iter().any(|x| e.key.is(l.board.relation(x))) {
            return;
        }
        if let Some(note) = e.changed() {
            self.send(Request::Connect { from: e.key.from, to: e.key.to, ty: Some(e.key.ty), note: Some(note) });
        }
    }

    /// 聚焦按钮 / F 键：没在聚焦就聚焦选中的那一张，在聚焦就退出。
    fn toggle_focus(&mut self) {
        if self.bar.tree.on {
            return;
        }
        let Some(l) = self.live.as_mut() else { return };
        l.camera.cancel();
        if self.bar.spot.active() {
            self.bar.spot.exit();
        } else if let [inst] = l.gesture.selected.iter().copied().collect::<Vec<_>>()[..] {
            { let h = self.here(); self.bar.spot.enter(inst, &self.snap, &self.theme, h) };
        }
    }

    /// Ctrl+L：整理当前空间。在框里整理框里的卡；在根空间整理选中的卡所在的区域（没选就整理视野中心的区域）。选中的卡钉住不动。
    /// 聚焦、树状图中不整理：它们从不改动保存的位置，看不见的卡被挪走也说不清。
    fn arrange(&mut self) {
        let Some(l) = self.live.as_ref() else { return };
        if self.bar.spot.active() || self.bar.tree.on {
            return;
        }
        let space = l.camera.here();
        let pinned: Vec<Id> = l.gesture.selected.iter().copied().collect();
        let picked = self.snap.instances.iter().find(|i| pinned.contains(&i.id) && i.parent == space).map(|i| i.region);
        if let Some(region) = picked.or_else(|| self.region_here()) {
            self.send(Request::Arrange { space, region, pinned, spacing: self.theme.layout.spacing });
        }
    }

    /// 搜索结果选了一条：选中它的卡，路径设到它所在的框，相机对准它、放大到能看清卡片。
    fn jump(&mut self, node: Id) {
        let card = self.theme.lod.label_to_card;
        let Some(l) = self.live.as_mut() else { return };
        // 按白板正在画的那份快照找（路径要和画出来的空间一致）。
        let Some(c) = l.shown.clone() else { return };
        let Some(inst) = c.snap.instances.iter().find(|i| i.node == node) else { return };
        l.gesture.selected = [inst.id].into();
        let zoom = l.view.zoom.max(card * 1.5);
        l.camera.show(inst.id, zoom, &mut l.view, &c.snap, &mut l.board);
        self.bar.search.close();
    }

    /// Esc：在聚焦就返回上一层聚焦，否则飞出一层框。
    fn escape(&mut self) {
        if self.bar.spot.active() {
            let h = self.here();
            self.bar.spot.back(&self.snap, &self.theme, h);
        } else if let Some(depth) = self.live.as_ref().map(|l| l.camera.path().len()).filter(|&d| d > 0) {
            self.fly_out(depth - 1);
        }
        if let Some(l) = &self.live {
            l.window.request_redraw();
        }
    }

    /// 退到第 level 层（Esc、点面包屑）。
    fn fly_out(&mut self, level: usize) {
        let area = self.board_area();
        let Some(l) = self.live.as_mut() else { return };
        let Some(c) = l.shown.clone() else { return };
        let now = l.start.elapsed().as_secs_f64();
        l.camera.fly_out(level, &mut l.view, &c.snap, &c.spaces, &mut l.board, area, self.bar.shown(), now, &self.theme);
        l.window.request_redraw();
    }

    /// 双击框：飞进去。
    fn fly_in(&mut self, frame: Id) {
        let area = self.board_area();
        let Some(l) = self.live.as_mut() else { return };
        let Some(c) = l.shown.clone() else { return };
        let now = l.start.elapsed().as_secs_f64();
        l.camera.fly_in(frame, &l.view, &c.snap, &c.spaces, area, self.bar.shown(), now, &self.theme);
        l.window.request_redraw();
    }

    /// 拖动松手时鼠标下面最深的那个框（拖着的卡和它们里面的不算）；没有就是 None（留在当前空间）。
    /// 按白板上一帧画出来的矩形找，和看到的一致。
    fn drop_target(&self, ids: &HashSet<Id>) -> Option<Id> {
        let l = self.live.as_ref()?;
        let (c, p) = (l.shown.as_ref()?, l.cursor?.map(|v| v as f32));
        let (snap, sp) = (&c.snap, &c.spaces);
        let id = |k: usize| snap.instances[sp.items[k].inst].id;
        let depth = |mut k: usize| {
            let mut n = 0;
            for _ in 0..kb_layout::space::DEPTH {
                if ids.contains(&id(k)) {
                    return None;
                }
                match sp.spaces[sp.items[k].space].owner {
                    Some(o) => (k, n) = (o, n + 1),
                    None => break,
                }
            }
            Some(n)
        };
        l.board
            .within([p[0], p[1], p[0], p[1]])
            .into_iter()
            .filter_map(|f| sp.at.get(&f).copied().filter(|&k| sp.items[k].frame.is_some()))
            .filter_map(|k| Some((depth(k)?, id(k))))
            .max_by_key(|&(n, _)| n)
            .map(|(_, f)| f)
    }

    /// 白板露出来的那块（聊天栏右边），屏幕物理像素 [x0, y0, x1, y1]：飞相机按它取景。
    fn board_area(&self) -> [f64; 4] {
        let size = self.live.as_ref().map_or([0.0; 2], |l| l.view.size);
        [self.side_width(), 0.0, size[0], size[1]]
    }

    /// 建好后（Created 回来时）进入编辑。不在卡片级别时先把镜头拉近到卡片级、对准新卡，好在上面写字。
    fn create_at(&mut self, pos: [f64; 2]) {
        let card = self.theme.lod.label_to_card;
        if let Some(l) = self.live.as_mut() {
            l.camera.cancel();
            if l.board.lod() != kb_theme::Lod::Card {
                l.view.zoom = card * 1.5;
                l.view.center_on(pos);
            }
        }
        let here = self.live.as_ref().and_then(|l| l.camera.here());
        _ = self.send(Request::Create { pos, here });
    }

    fn start_edit(&mut self, inst: Id) {
        let Some(i) = self.snap.instances.iter().find(|i| i.id == inst) else { return };
        let Some(n) = self.snap.nodes.get(&i.node) else { return };
        let (node, title, body) = (i.node, n.title.clone(), n.body.clone());
        // 正在编辑的别的卡先保存：编辑只有一个槽，直接覆盖会丢掉没存的字。
        self.finish_edit();
        let Some(l) = self.live.as_mut() else { return };
        l.gesture.selected = [inst].into();
        l.editing = Some(Editing::Card(Edit::new(inst, node, title, body, l.board.space())));
    }

    /// 保存并结束编辑（卡或批注）。
    fn finish_edit(&mut self) {
        match self.live.as_mut().and_then(|l| l.editing.take()) {
            Some(Editing::Card(e)) => self.save_card(e),
            Some(Editing::Note(e)) => self.save_note(e),
            None => {}
        }
    }

    /// 保存卡：只发真的变了的字段；标题清空算没改。
    fn save_card(&mut self, e: Edit) {
        let title = Some(e.title).filter(|t| !t.trim().is_empty() && *t != e.start.0);
        let body = Some(e.body).filter(|b| *b != e.start.1);
        if title.is_some() || body.is_some() {
            self.send(Request::Patch { node: e.node, title, body });
        }
    }

    /// 聊天栏此刻盖住的宽度（物理像素）；收起时为 0。
    fn side_width(&self) -> f64 {
        let dpr = self.live.as_ref().map_or(1.0, |l| l.view.dpr);
        if self.pane.folded { 0.0 } else { self.theme.ui_style("chat", &[]).size[0] as f64 * dpr }
    }

    /// 当前视口所在的区域：在框里就是框所在的区域；在根空间是露出来的白板中心最近的那张卡所在的区域（新会话的活跃区域）。
    fn region_here(&self) -> Option<Id> {
        let l = self.live.as_ref()?;
        if let Some(f) = l.camera.here() {
            return self.snap.instances.iter().find(|i| i.id == f).map(|i| i.region);
        }
        let x = (self.side_width() + l.view.size[0]) / 2.0;
        let c = l.view.to_world([x, l.view.size[1] / 2.0]);
        let d2 = |p: [f64; 2]| (p[0] - c[0]).powi(2) + (p[1] - c[1]).powi(2);
        self.snap.instances.iter().filter(|i| i.parent.is_none()).min_by(|a, b| d2(a.pos).total_cmp(&d2(b.pos))).map(|i| i.region)
    }

    /// 白板聚焦到一块区域：先回根空间（区域按世界坐标取景），再整块放进聊天栏右边露出来的地方。
    fn focus_region(&mut self, region: Id) {
        let side = self.side_width();
        let margin = self.theme.ui_style("chat", &[]).padding as f64;
        let Some(l) = self.live.as_mut() else { return };
        l.camera.home(&mut l.board);
        let size = [l.view.size[0] - side, l.view.size[1]];
        let v = crate::chat::preview::fit(&self.snap, &self.theme, self.space.geometry, region, size, margin * l.view.dpr * 2.0, 0.0, l.view.dpr, f64::INFINITY);
        l.view.zoom = v.zoom;
        l.view.pan = [v.pan[0] + side, v.pan[1]];
    }

    /// 换上知识库最新的快照：聚焦结果按新快照重算，解不开的图下次再试。
    fn take_snap(&mut self) {
        self.snap = self.feed.load_full();
        let h = self.here();
        self.bar.spot.refresh(&self.snap, &self.theme, h);
        if let Some(l) = &mut self.live {
            l.surface.retry_images();
        }
    }

    fn redraw(&mut self) {
        // AI 一轮进行中：取走已经到的事件；这一轮改白板的操作记成一次动作。
        for ops in self.pane.poll() {
            self.send(Request::Record(ops));
        }
        // 预览在后台画好的，每帧开头收；不靠聊天栏这一帧画不画它。
        self.pane.previews.poll();
        self.pane.previews.set_space(self.space);
        let canvas_here = self.region_here();
        let side = self.side_width() as f32;
        let crumb_names = self.live.as_ref().map_or_else(Vec::new, |l| crate::crumbs::names(&self.snap, l.camera.path()));
        let (out, send_key, bar_out, new_card, crumb_out) = {
            let Some(l) = self.live.as_mut() else { return };
            let now = l.start.elapsed().as_secs_f64();
            // 换上后台做好的白板缓存（旧的送回后台释放）、聚焦排好的一圈。
            if let Some(c) = l.cull.take() {
                // 新快照可能改了当前框的祖先（撤销、改挂）：路径按它重算。
                l.camera.sync(&c.snap);
                l.board.set_space(l.camera.here());
                l.shown = Some(c.clone());
                if let Some(old) = l.board.install(c) {
                    l.cull.discard(old);
                }
            }
            let reduced = crate::os_motion::reduced();
            l.camera.set_reduced_motion(reduced);
            // 相机飞一步（到了就进框），再按新视口画这一帧。
            if let Some(c) = l.shown.clone() {
                l.camera.tick(&mut l.view, &c.snap, &c.spaces, &mut l.board, self.bar.shown(), now, &self.theme);
            }
            if self.pending == 0 && l.board.rev() >= Some(self.snap.rev) {
                self.settle = None;
            }
            self.bar.poll(&self.snap, &self.theme, (l.board.space(), self.space));
            let pane = &mut self.pane;
            // 拖动、框选时不算悬停，免得一路掠过的卡片都闪一下；鼠标在聊天栏上时也不算。
            let bar = &mut self.bar;
            let free = l.cursor.filter(|p| !l.gesture.busy() && !pane.over(*p) && !bar.over(*p)).map(|p| p.map(|v| v as f32));
            // 鼠标在建议线的按钮上：白板不算悬停（按钮下面可能压着别的卡）。
            let cursor = free.filter(|p| !self.edges.over([p[0] as f64, p[1] as f64]));
            // 拖动预览：祖先也选中的卡跟着框走，不再自己加一次位移（和松手时 ops::lifted 同一份规则）。
            let lifting = l.gesture.drag_offset(&l.view).map(|d| (l.shown.as_ref().map_or_else(|| l.gesture.selected.clone(), |c| crate::ops::lifted(&c.snap, &l.gesture.selected)), d));
            let ui = Ui {
                cursor,
                selected: &l.gesture.selected,
                drag: match &lifting {
                    Some((ids, d)) => Some((ids, *d)),
                    None => self.settle.as_ref().map(|(ids, d)| (ids, *d)),
                },
                marquee: l.gesture.marquee(),
                editing: match &l.editing {
                    Some(Editing::Card(e)) => Some(e.inst),
                    _ => None,
                },
                link: l.gesture.link(),
                note_edit: match &l.editing {
                    Some(Editing::Note(n)) => Some(&n.key),
                    _ => None,
                },
                ink: self.sketch.active(),
                focus: bar.view(),
                sketch: self.sketch.live.as_ref(),
                proposals: &self.proposals,
            };
            l.board.set_reduced_motion(reduced);
            let frame = l.board.frame(&self.snap, &l.view, &self.theme, &ui, now);
            // 白板报的进入 / 退出：换坐标系（下一帧画面不动）。
            if let Some(c) = l.shown.clone() {
                l.camera.follow(frame.enter, frame.exit, &mut l.view, &c.snap, &c.spaces, &mut l.board, bar.shown());
            }
            if let Some(job) = l.board.take_job() {
                l.cull.submit(move || job.run());
            }
            let dpr = l.view.dpr as f32;

            // 聊天栏：kb-ui 画在白板上面。
            let input = l.uin.take();
            let mut st = std::mem::take(&mut pane.ui);
            st.set_reduced(reduced);
            let mut chat_ui = kb_ui::Ui::new(&self.theme, &mut st, &input, dpr, now);
            let fields = pane.frame(&mut chat_ui, &self.snap, &self.theme, [l.view.size[0] as f32, l.view.size[1] as f32], dpr, &self.proposals);
            let out = chat_ui.finish();
            pane.ui = st;

            // 右上角的工具条：另一份 kb-ui 状态，和聊天栏互不干扰。
            let mut bst = std::mem::take(&mut bar.ui);
            bst.set_reduced(reduced);
            let mut bar_ui = kb_ui::Ui::new(&self.theme, &mut bst, &input, dpr, now);
            let can_focus = l.gesture.selected.len() == 1;
            let query_rect = bar.frame(&mut bar_ui, &self.theme, [l.view.size[0] as f32, l.view.size[1] as f32], dpr, can_focus);
            let bar_out = bar_ui.finish();
            bar.ui = bst;

            // 顶部的面包屑：又一份 kb-ui 状态。
            let mut cst = std::mem::take(&mut self.crumbs.ui);
            cst.set_reduced(reduced);
            let mut crumb_ui = kb_ui::Ui::new(&self.theme, &mut cst, &input, dpr, now);
            self.crumbs.frame(&mut crumb_ui, &self.theme, &crumb_names, side, dpr);
            let crumb_out = crumb_ui.finish();
            self.crumbs.ui = cst;

            // 左下角的手绘工具：再一份 kb-ui 状态。
            let mut ist = std::mem::take(&mut self.ink.ui);
            ist.set_reduced(reduced);
            let mut ink_ui = kb_ui::Ui::new(&self.theme, &mut ist, &input, dpr, now);
            self.ink.frame(&mut ink_ui, &self.theme, side, [l.view.size[0] as f32, l.view.size[1] as f32], dpr, &self.sketch);
            let ink_out = ink_ui.finish();
            self.ink.ui = ist;
            // 建议线上的确认 / 拒绝：又一份 kb-ui 状态，按这一帧画出来的线放。
            let mut est = std::mem::take(&mut self.edges.ui);
            est.set_reduced(reduced);
            let mut edge_ui = kb_ui::Ui::new(&self.theme, &mut est, &input, dpr, now);
            self.edges.frame(&mut edge_ui, &self.theme, &l.board, free, dpr);
            // 提议框的确认 / 拒绝也画在这一份里；不摆在聊天栏、工具条、顶栏上。
            self.props.frame(&mut edge_ui, &self.theme, &l.board, dpr, side, &[&bar.hits, &self.crumbs.hits, &self.ink.hit], &mut self.edges.hits);
            // 调色盘也在这一份里，跟着选区；正在编辑卡片时不出（输入框在卡上，涂改等写完再说）。
            if l.editing.is_none() {
                let win = [l.view.size[0] as f32, l.view.size[1] as f32];
                self.paint.frame(&mut edge_ui, &self.theme, &l.board, &self.snap, &l.gesture.selected, dpr, side, win, &[&bar.hits, &self.crumbs.hits, &self.ink.hit], &mut self.edges.hits);
            }
            let edge_out = edge_ui.finish();
            self.edges.ui = est;
            // 调色盘点了一块：选中的这些一起改，一次动作。
            if let (Some(it), Some(ops)) = (self.paint.handle(&edge_out.events, &self.theme), &self.ops) {
                ops.send(Request::Restyle { ids: l.gesture.selected.clone(), keys: it.keys() });
                self.pending += 1;
            }

            let mut new_card = None;
            match self.ink.handle(&ink_out.events, &self.theme, &self.sketch) {
                // 新建卡片：放在白板露出来的部分（聊天栏右边）的正中间。
                Some(ink_bar::Intent::NewCard) => new_card = Some(l.view.to_world([(side as f64 + l.view.size[0]) / 2.0, l.view.size[1] / 2.0])),
                Some(pick) => self.sketch.pick(pick),
                None => {}
            }
            let grab = std::mem::take(&mut bar.search.grab);

            let mut done = false;
            let mut send_key = false;
            let theme = &self.theme;
            let (egui, again) = l.egui.run(&l.window, |ctx| {
                done = match l.editing.as_mut() {
                    Some(Editing::Card(e)) => matches!(edit::show(ctx, e, frame.edit.as_ref(), dpr), edit::Outcome::Done),
                    Some(Editing::Note(n)) => matches!(note_edit::show(ctx, n, &l.board, theme, l.view.zoom as f32, dpr), edit::Outcome::Done),
                    None => false,
                };
                send_key = pane.fields(ctx, &fields, theme, dpr);
                board_bar::search_field(ctx, &mut bar.search.query, query_rect, theme, dpr, grab);
            });
            let mut list = frame.list;
            list.items.extend(out.list.items.iter().cloned());
            list.items.extend(bar_out.list.items.iter().cloned());
            list.items.extend(crumb_out.list.items.iter().cloned());
            list.items.extend(edge_out.list.items.iter().cloned());
            list.items.extend(ink_out.list.items.iter().cloned());
            l.surface.present(&list, egui);
            l.next_repaint = again.map(|d| Instant::now() + d);
            // 预览、聚焦在后台算着时也继续画，算好那帧换上。
            if frame.animating || l.camera.flying() || crumb_out.animating || pane.previews.busy() || pane.links.busy() || self.bar.busy() || out.animating || bar_out.animating || edge_out.animating || ink_out.animating || again.is_some_and(|d| d.is_zero()) {
                l.window.request_redraw();
            }
            // 换了空间（进出框）：输入框的位置属于旧空间，保存并结束。
            let left = matches!(&l.editing, Some(Editing::Card(e)) if e.space != l.board.space());
            if done || left {
                self.finish_edit();
            }
            if let Some(it) = self.edges.handle(&edge_out.events) {
                let (s, confirm) = match it {
                    edge_bar::Intent::Confirm(s) => (s, true),
                    edge_bar::Intent::Reject(s) => (s, false),
                };
                if let Some(ops) = &self.ops {
                    ops.send(Request::Restate { from: s.from, to: s.to, ty: s.ty, confirm });
                    self.pending += 1;
                }
            }
            if let Some((key, accept)) = self.props.handle(&edge_out.events) {
                self.send(Request::resolve(key, accept));
            }
            (out, send_key, bar_out, new_card, crumb_out)
        };
        if let Some(level) = self.crumbs.handle(&crumb_out.events, crumb_names.len().saturating_sub(1)) {
            self.fly_out(level);
        }
        if let Some(pos) = new_card {
            self.create_at(pos);
        }
        for it in self.bar.handle(&bar_out.events) {
            match it {
                board_bar::Intent::Pick(node) => self.jump(node),
                board_bar::Intent::Focus => self.toggle_focus(),
                board_bar::Intent::Back => { let h = self.here(); self.bar.spot.back(&self.snap, &self.theme, h) },
                board_bar::Intent::Depth(n) => {
                    self.bar.spot.depth = n;
                    { let h = self.here(); self.bar.spot.refresh(&self.snap, &self.theme, h) };
                }
                board_bar::Intent::Filter(n) => {
                    self.bar.spot.filter = n;
                    { let h = self.here(); self.bar.spot.refresh(&self.snap, &self.theme, h) };
                }
            }
        }
        if let Some(q) = self.bar.search.due() {
            self.send(Request::Search(q));
        }
        for (region, rev) in self.pane.previews.take_wanted() {
            self.send(Request::Canvas { region, rev });
        }
        for (id, rev) in self.pane.previews.take_wanted_cards() {
            self.send(Request::Component { id, rev });
        }
        let intents = self.pane.handle(&out, send_key, canvas_here);
        let any = !intents.is_empty() || !out.events.is_empty();
        for it in intents {
            match it {
                Intent::Send(req) => _ = self.send(req),
                Intent::Focus(region) => self.focus_region(region),
                Intent::Jump(node) => self.jump(node),
            }
        }
        if let (true, Some(l)) = (any, &self.live) {
            l.window.request_redraw();
        }
    }
}
