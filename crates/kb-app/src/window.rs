//! 窗口和事件：滚轮以鼠标为中心缩放，右键 / 中键拖动平移，左键手势交给 interact（选中、拖动、框选、双击），
//! 键盘撤销重做、卡片编辑；鼠标位置给白板做悬停；主题文件变了就重新加载。
//! 静止时不刷新：只有输入、主题变化、数据更新、白板还有过渡在跑、或输入框要闪光标时才画下一帧。

use std::{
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
    edit::{self, Edit},
    egui_layer::Egui,
    interact::{Action, Interact},
    ops::Ops,
    surface::Surface,
    themes::Files,
};

/// 后台线程发来的事件。
enum Changed {
    Theme,
    /// 知识库发布了新快照。
    Data,
}

/// engine 是 None（假数据）时只能看、能选、能拖着玩，不写库。
pub fn run(feed: Arc<Feed>, engine: Option<Engine>, files: Files, close_after: Option<f64>) {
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
    let mut app = App { feed, snap, files, theme, proxy, close_at: close_after.map(|s| Instant::now() + Duration::from_secs_f64(s)), ops: engine.map(Ops::new), live: None };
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
    live: Option<Live>,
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
        });
    }

    fn user_event(&mut self, _: &ActiveEventLoop, event: Changed) {
        match event {
            Changed::Theme => self.files.reload(&mut self.theme),
            Changed::Data => self.snap = self.feed.load_full(),
        }
        if let Some(l) = &self.live {
            l.window.request_redraw();
        }
    }

    fn window_event(&mut self, el: &ActiveEventLoop, _: WindowId, event: WindowEvent) {
        let Some(l) = self.live.as_mut() else { return };
        let consumed = l.egui.on_event(&l.window, &event);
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
                    ("z", false) => self.history(|o| o.undo()),
                    ("z", true) | ("y", _) => self.history(|o| o.redo()),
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
                    (MouseButton::Left, ElementState::Pressed) if !consumed && !over_input => {
                        // 点到输入框外面：先保存当前编辑，再照常处理这一下点击。
                        self.finish_edit();
                        self.press();
                    }
                    (MouseButton::Left, ElementState::Released) => self.release(),
                    (MouseButton::Right | MouseButton::Middle, s) => l.pan = if s == ElementState::Pressed { l.cursor } else { None },
                    _ => return,
                }
            }
            WindowEvent::MouseWheel { delta, .. } if !consumed => {
                let notches = match delta {
                    MouseScrollDelta::LineDelta(_, y) => y as f64,
                    MouseScrollDelta::PixelDelta(p) => p.y / 120.0,
                };
                let v = &self.theme.view;
                let at = l.cursor.unwrap_or([l.view.size[0] / 2.0, l.view.size[1] / 2.0]);
                l.view.zoom_at(at, (notches * v.wheel).exp(), [v.zoom_min, v.zoom_max]);
            }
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
    fn snap_now(&mut self) {
        self.snap = self.feed.load_full();
    }

    /// 撤销 / 重做，然后取最新快照。
    fn history(&mut self, f: impl FnOnce(&mut Ops)) {
        if let Some(ops) = self.ops.as_mut() {
            f(ops);
            self.snap_now();
        }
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
        if let Some(Action::Move(ids, delta)) = l.gesture.release(l.shift, &l.view) {
            let snap = self.snap.clone();
            if let Some(ops) = self.ops.as_mut() {
                ops.shift(&snap, &ids, delta);
                self.snap_now();
            }
        }
    }

    fn create_at(&mut self, pos: [f64; 2]) {
        let snap = self.snap.clone();
        let Some(ops) = self.ops.as_mut() else { return };
        let made = ops.create(&snap, pos);
        self.snap_now();
        if let Some((_, inst)) = made {
            self.start_edit(inst);
            // 新卡片的标题留空让用户直接写（命令层不接受空标题，所以先放了占位名；保存时空标题 = 不改名）。
            if let Some(e) = self.live.as_mut().and_then(|l| l.editing.as_mut()) {
                e.title.clear();
            }
        }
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
        let title = Some(e.title.as_str()).filter(|t| !t.trim().is_empty() && *t != n.title);
        let body = Some(e.body.as_str()).filter(|b| *b != n.body);
        if let Some(ops) = self.ops.as_mut() {
            ops.patch(e.node, title, body);
            self.snap_now();
        }
    }

    fn redraw(&mut self) {
        let Some(l) = self.live.as_mut() else { return };
        let now = l.start.elapsed().as_secs_f64();
        // 拖动、框选时不算悬停，免得一路掠过的卡片都闪一下。
        let cursor = l.cursor.filter(|_| !l.gesture.busy()).map(|p| p.map(|v| v as f32));
        let ui = Ui {
            cursor,
            selected: &l.gesture.selected,
            drag: l.gesture.drag_offset(&l.view),
            marquee: l.gesture.marquee(),
            editing: l.editing.as_ref().map(|e| e.inst),
        };
        let frame = l.board.frame(&self.snap, &l.view, &self.theme, &ui, now);
        let dpr = l.view.dpr as f32;
        let mut done = false;
        let (egui, again) = l.egui.run(&l.window, |ctx| {
            if let Some(e) = l.editing.as_mut() {
                done = matches!(edit::show(ctx, e, frame.edit.as_ref(), dpr), edit::Outcome::Done);
            }
        });
        l.surface.present(&frame.list, egui);
        l.next_repaint = again.map(|d| Instant::now() + d);
        if frame.animating || again.is_some_and(|d| d.is_zero()) {
            l.window.request_redraw();
        }
        if done {
            self.finish_edit();
            if let Some(l) = &self.live {
                l.window.request_redraw();
            }
        }
    }
}
