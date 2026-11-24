//! 窗口和事件：滚轮以鼠标为中心缩放，右键 / 中键拖动平移，左键手势交给 interact（选中、拖动、框选、双击），
//! 键盘撤销重做、卡片编辑；鼠标位置给白板做悬停；主题文件变了就重新加载。
//! 静止时不刷新：只有输入、主题变化、数据更新、白板还有过渡在跑、或输入框要闪光标时才画下一帧。
//! 写入一律发给命令线程（ops.rs），这里不等结果：拖动松手后卡片按预览位置画着，直到那次写入的快照回来。
//! 左边的聊天栏（chat/）用 kb-ui 画，叠在白板上；落在聊天栏上的鼠标不给白板。AI 每来一个事件就叫醒一次（`Changed::Ai`），重画时取走。

use std::{
    collections::HashSet,
    path::PathBuf,
    sync::Arc,
    time::{Duration, Instant},
};

use kb_command::Engine;
use kb_domain::{Id, Snapshot};
use kb_scene::{Board, Ui, Viewport};
use kb_store::Feed;
use kb_theme::Theme;
use winit::{
    application::ApplicationHandler,
    dpi::LogicalSize,
    event::{ElementState, MouseButton, MouseScrollDelta, WindowEvent},
    event_loop::{ActiveEventLoop, ControlFlow, EventLoop, EventLoopProxy},
    keyboard::Key,
    window::{Window, WindowId},
};

use crate::{
    chat::{ChatPane, Intent},
    edit::{self, Edit},
    egui_layer::Egui,
    interact::{Action, Interact},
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
pub fn run(feed: Arc<Feed>, engine: Option<(Arc<Engine>, PathBuf)>, files: Files, close_after: Option<f64>) {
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
    let mut app = App { feed, snap, files, theme, proxy, close_at, ops, pending: 0, settle: None, live: None, pane: ChatPane::default() };
    // 打开时读最近的会话、准备 AI（命令线程上做）。
    app.send(Request::Open);
    el.run_app(&mut app).expect("运行失败");
}

struct App {
    feed: Arc<Feed>,
    snap: Arc<Snapshot>,
    files: Files,
    theme: Theme,
    proxy: EventLoopProxy<Changed>,
    close_at: Option<Instant>,
    ops: Option<Ops>,
    /// 发出还没做完的请求数。不为零时不换快照（等 Applied 一起换），免得预览偏移和新位置叠加一帧。
    pending: usize,
    /// 拖动松手后、move 的快照回来前，这些卡按这个偏移画（乐观的临时状态）。
    settle: Option<(HashSet<Id>, [f64; 2])>,
    live: Option<Live>,
    pane: ChatPane,
}

struct Live {
    window: Arc<Window>,
    surface: Surface,
    board: Board,
    view: Viewport,
    egui: Egui,
    cursor: Option<[f64; 2]>,
    /// 右键 / 中键拖动平移时上一个鼠标位置。
    pan: Option<[f64; 2]>,
    shift: bool,
    ctrl: bool,
    gesture: Interact,
    editing: Option<Edit>,
    /// egui 要求的下一次重绘时间（光标闪烁）。
    next_repaint: Option<Instant>,
    start: Instant,
    uin: UiInput,
}

impl ApplicationHandler<Changed> for App {
    fn resumed(&mut self, el: &ActiveEventLoop) {
        if self.live.is_some() {
            return;
        }
        let attrs = Window::default_attributes().with_title("Knowledge Engine").with_inner_size(LogicalSize::new(1280.0, 800.0));
        let window = Arc::new(el.create_window(attrs).expect("建窗口"));
        let surface = Surface::new(window.clone());
        let [w, h] = surface.size();
        let mut view = Viewport { pan: [0.0, 0.0], zoom: self.theme.view.zoom_start, dpr: window.scale_factor(), size: [w as f64, h as f64] };
        view.center_on(crate::focus::home(&self.snap));
        let proxy = self.proxy.clone();
        kb_theme::watch(self.files.layers.clone(), move || {
            let _ = proxy.send_event(Changed::Theme);
        });
        let board = Board::new(&self.theme, view.zoom);
        self.live = Some(Live {
            egui: Egui::new(&window),
            window,
            surface,
            board,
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
        });
    }

    fn user_event(&mut self, _: &ActiveEventLoop, event: Changed) {
        match event {
            Changed::Theme => self.files.reload(&mut self.theme),
            Changed::Data if self.pending == 0 => self.snap = self.feed.load_full(),
            Changed::Data | Changed::Ai => {}
            Changed::Applied(reply) => {
                self.pending -= 1;
                self.snap = self.feed.load_full();
                if self.pending == 0 {
                    self.settle = None;
                }
                match reply {
                    Reply::Created(Some(inst)) => {
                        self.start_edit(inst);
                        // 新卡片的标题留空让用户直接写（命令层不接受空标题，所以先放了占位名；保存时空标题 = 不改名）。
                        if let Some(e) = self.live.as_mut().and_then(|l| l.editing.as_mut()) {
                            e.title.clear();
                        }
                    }
                    Reply::Opened { session, messages, ai } => self.pane.opened(session, &messages, ai),
                    Reply::Turn { session, turn, canvas } => self.pane.started(session, turn, canvas),
                    Reply::Ai(info) => self.pane.ai = info,
                    Reply::Created(None) | Reply::Done => {}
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
        // 鼠标在聊天栏上：按下、滚轮、悬停都不给白板。
        let on_chat = l.cursor.is_some_and(|p| self.pane.over(p));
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
                let Key::Character(c) = &event.logical_key else { return };
                if !l.ctrl {
                    return;
                }
                match (c.to_ascii_lowercase().as_str(), l.shift) {
                    ("z", false) => _ = self.send(Request::Undo),
                    ("z", true) | ("y", _) => _ = self.send(Request::Redo),
                    _ => return,
                }
            }
            WindowEvent::CursorMoved { position, .. } => {
                let p = [position.x, position.y];
                if let Some(prev) = l.pan {
                    l.view.pan = [l.view.pan[0] + p[0] - prev[0], l.view.pan[1] + p[1] - prev[1]];
                    l.pan = Some(p);
                }
                l.cursor = Some(p);
                l.gesture.moved(p, &l.board);
            }
            WindowEvent::CursorLeft { .. } => l.cursor = None,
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
    /// 发给命令线程；假数据（没有知识库）时什么也不做。返回发出去没有。
    fn send(&mut self, req: Request) -> bool {
        let Some(ops) = &self.ops else { return false };
        ops.send(req);
        self.pending += 1;
        true
    }

    /// 左键按下：交给手势；双击在卡片级别才有效（点和标签太小，没法在上面写字）。
    fn press(&mut self) {
        let Some(l) = self.live.as_mut() else { return };
        let Some(p) = l.cursor else { return };
        let action = l.gesture.press(p, l.shift, &l.board, &l.view, Instant::now());
        let card = l.board.lod() == kb_theme::Lod::Card;
        match action {
            Some(Action::Create(pos)) if card => self.create_at(pos),
            Some(Action::Edit(inst)) if card => self.start_edit(inst),
            _ => {}
        }
    }

    fn release(&mut self) {
        let Some(l) = self.live.as_mut() else { return };
        if let Some(Action::Move(ids, delta)) = l.gesture.release(l.shift, &l.view)
            && self.send(Request::Shift(ids.iter().copied().collect(), delta))
        {
            self.settle = Some((ids, delta));
        }
    }

    /// 建好后（Applied 回来时）进入编辑。
    fn create_at(&mut self, pos: [f64; 2]) {
        _ = self.send(Request::Create(pos));
    }

    fn start_edit(&mut self, inst: Id) {
        let Some(i) = self.snap.instances.iter().find(|i| i.id == inst) else { return };
        let Some(n) = self.snap.nodes.get(&i.node) else { return };
        let Some(l) = self.live.as_mut() else { return };
        l.gesture.selected = [inst].into();
        l.editing = Some(Edit::new(inst, i.node, n.title.clone(), n.body.clone()));
    }

    /// 保存并结束编辑：只发真的变了的字段；标题清空算没改。
    fn finish_edit(&mut self) {
        let Some(e) = self.live.as_mut().and_then(|l| l.editing.take()) else { return };
        let Some(n) = self.snap.nodes.get(&e.node) else { return };
        let title = Some(e.title).filter(|t| !t.trim().is_empty() && *t != n.title);
        let body = Some(e.body).filter(|b| *b != n.body);
        if title.is_some() || body.is_some() {
            self.send(Request::Patch { node: e.node, title, body });
        }
    }

    /// 聊天栏此刻盖住的宽度（物理像素）；收起时为 0。
    fn side_width(&self) -> f64 {
        let dpr = self.live.as_ref().map_or(1.0, |l| l.view.dpr);
        if self.pane.folded { 0.0 } else { self.theme.ui_style("chat", &[]).size[0] as f64 * dpr }
    }

    /// 当前视口所在的区域：露出来的白板中心最近的那张卡所在的区域（新会话的活跃区域）。
    fn region_here(&self) -> Option<Id> {
        let l = self.live.as_ref()?;
        let x = (self.side_width() + l.view.size[0]) / 2.0;
        let c = l.view.to_world([x, l.view.size[1] / 2.0]);
        let d2 = |p: [f64; 2]| (p[0] - c[0]).powi(2) + (p[1] - c[1]).powi(2);
        self.snap.instances.iter().min_by(|a, b| d2(a.pos).total_cmp(&d2(b.pos))).map(|i| i.region)
    }

    /// 白板聚焦到一块区域：整块放进聊天栏右边露出来的地方。
    fn focus_region(&mut self, region: Id) {
        let side = self.side_width();
        let margin = self.theme.ui_style("chat", &[]).padding as f64;
        let Some(l) = self.live.as_mut() else { return };
        let size = [l.view.size[0] - side, l.view.size[1]];
        let v = crate::chat::preview::fit(&self.snap, &self.theme, region, size, margin * l.view.dpr * 2.0, 0.0, l.view.dpr, f64::INFINITY);
        l.view.zoom = v.zoom;
        l.view.pan = [v.pan[0] + side, v.pan[1]];
    }

    fn redraw(&mut self) {
        // AI 一轮进行中：取走已经到的事件；这一轮改白板的操作记成一次动作。
        for ops in self.pane.poll() {
            self.send(Request::Record(ops));
        }
        let canvas_here = self.region_here();
        let (out, send_key) = {
            let Some(l) = self.live.as_mut() else { return };
            let now = l.start.elapsed().as_secs_f64();
            let pane = &mut self.pane;
            // 拖动、框选时不算悬停，免得一路掠过的卡片都闪一下；鼠标在聊天栏上时也不算。
            let cursor = l.cursor.filter(|p| !l.gesture.busy() && !pane.over(*p)).map(|p| p.map(|v| v as f32));
            let ui = Ui {
                cursor,
                selected: &l.gesture.selected,
                drag: match l.gesture.drag_offset(&l.view) {
                    Some(d) => Some((&l.gesture.selected, d)),
                    None => self.settle.as_ref().map(|(ids, d)| (ids, *d)),
                },
                marquee: l.gesture.marquee(),
                editing: l.editing.as_ref().map(|e| e.inst),
            };
            let frame = l.board.frame(&self.snap, &l.view, &self.theme, &ui, now);
            let dpr = l.view.dpr as f32;

            // 聊天栏：kb-ui 画在白板上面。
            let input = l.uin.take();
            let mut st = std::mem::take(&mut pane.ui);
            let mut chat_ui = kb_ui::Ui::new(&self.theme, &mut st, &input, dpr, now);
            let fields = pane.frame(&mut chat_ui, &self.snap, &self.theme, [l.view.size[0] as f32, l.view.size[1] as f32], dpr);
            let out = chat_ui.finish();
            pane.ui = st;

            let mut done = false;
            let mut send_key = false;
            let theme = &self.theme;
            let (egui, again) = l.egui.run(&l.window, |ctx| {
                if let Some(e) = l.editing.as_mut() {
                    done = matches!(edit::show(ctx, e, frame.edit.as_ref(), dpr), edit::Outcome::Done);
                }
                send_key = pane.fields(ctx, &fields, theme, dpr);
            });
            let mut list = frame.list;
            list.items.extend(out.list.items.iter().cloned());
            l.surface.present(&list, egui);
            l.next_repaint = again.map(|d| Instant::now() + d);
            if frame.animating || out.animating || again.is_some_and(|d| d.is_zero()) {
                l.window.request_redraw();
            }
            if done {
                self.finish_edit();
            }
            (out, send_key)
        };
        let intents = self.pane.handle(&out, send_key, canvas_here);
        let any = !intents.is_empty() || !out.events.is_empty();
        for it in intents {
            match it {
                Intent::Send(req) => _ = self.send(req),
                Intent::Focus(region) => self.focus_region(region),
            }
        }
        if let (true, Some(l)) = (any, &self.live) {
            l.window.request_redraw();
        }
    }
}
