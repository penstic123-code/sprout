//! 窗口和事件：把鼠标、滚轮、改尺寸接到相机，把键盘和输入法交给 egui，每帧组装画面。

use std::{path::PathBuf, sync::Arc, time::Instant};

use vello::{
    Scene,
    kurbo::{Point, Shape, Vec2},
};
use winit::{
    application::ApplicationHandler,
    dpi::LogicalSize,
    event::{ElementState, MouseButton, MouseScrollDelta, WindowEvent},
    event_loop::{ActiveEventLoop, ControlFlow, EventLoop},
    window::{Window, WindowId},
};

use crate::{
    auto::{self, Auto},
    board::Board,
    camera::Camera,
    gpu::{EguiFrame, Gpu},
    input_style, logcount, readback,
    sidebar::{self, Sidebar},
    text::Text,
};

/// 额外的 egui 界面（8.2 用它在卡片上盖输入框）。
pub type Overlay = Box<dyn FnMut(&egui::Context, &Camera)>;

pub struct Options {
    /// Some(n)：自动跑 n 帧后退出。
    pub auto: Option<u32>,
    pub vsync: bool,
    pub overlay: Option<Overlay>,
    /// 自动模式结束时的截图位置。
    pub shot: Option<PathBuf>,
}

pub fn run(opts: Options) {
    logcount::init();
    let el = EventLoop::new().expect("事件循环");
    el.run_app(&mut App { opts, live: None }).expect("运行失败");
}

struct App {
    opts: Options,
    live: Option<Live>,
}

struct Live {
    window: Arc<Window>,
    gpu: Gpu,
    egui: egui_winit::State,
    board: Board,
    sidebar: Sidebar,
    scene: Scene,
    cam: Camera,
    draft: String,
    focused: bool,
    cursor: Point,
    drag: Option<Point>,
    auto: Option<Auto>,
    next_repaint: Option<Instant>,
}

impl ApplicationHandler for App {
    fn resumed(&mut self, el: &ActiveEventLoop) {
        if self.live.is_some() {
            return;
        }
        let attrs = Window::default_attributes()
            .with_title("Knowledge Engine · spike")
            .with_inner_size(LogicalSize::new(auto::SIZES[0].0, auto::SIZES[0].1));
        let window = Arc::new(el.create_window(attrs).expect("建窗口"));
        let gpu = Gpu::new(window.clone(), self.opts.vsync);
        let ctx = egui::Context::default();
        input_style::apply(&ctx);
        let dpr = window.scale_factor();
        let egui = egui_winit::State::new(ctx, egui::ViewportId::ROOT, &window, Some(dpr as f32), None, None);
        let mut text = Text::default();
        let cam = Camera { pan: Vec2::new(sidebar::WIDTH + 40.0, 40.0) * dpr, zoom: 1.0, dpr };
        let auto = self.opts.auto.map(|n| Auto::new(n, &cam));
        let info = gpu.adapter_info();
        println!("adapter={} backend={:?} type={:?}", info.name, info.backend, info.device_type);
        self.live = Some(Live {
            board: Board::new(&mut text),
            sidebar: Sidebar::new(&mut text),
            scene: Scene::new(),
            window,
            gpu,
            egui,
            cam,
            // 自动模式预填一句，截图里能看到 egui 输入框和中文字体都在。
            draft: if auto.is_some() { "egui 输入框 · 中文 English".into() } else { String::new() },
            focused: false,
            cursor: Point::ZERO,
            drag: None,
            auto,
            next_repaint: None,
        });
    }

    fn window_event(&mut self, el: &ActiveEventLoop, _: WindowId, event: WindowEvent) {
        let Some(l) = self.live.as_mut() else { return };
        let resp = l.egui.on_window_event(&l.window, &event);
        let side_px = sidebar::WIDTH * l.cam.dpr;
        match event {
            WindowEvent::CloseRequested => el.exit(),
            WindowEvent::Resized(s) => l.gpu.resize(s.width, s.height),
            WindowEvent::ScaleFactorChanged { scale_factor, .. } => l.cam.dpr = scale_factor,
            WindowEvent::CursorMoved { position, .. } => {
                let p = Point::new(position.x, position.y);
                if let Some(prev) = l.drag {
                    l.cam.pan += p - prev;
                    l.drag = Some(p);
                }
                l.cursor = p;
            }
            WindowEvent::MouseInput { state, button: MouseButton::Left, .. } => {
                let on_board = l.cursor.x > side_px && !l.egui.egui_ctx().is_pointer_over_egui();
                l.drag = (state == ElementState::Pressed && on_board && !resp.consumed).then_some(l.cursor);
            }
            WindowEvent::MouseWheel { delta, .. } if l.cursor.x > side_px && !resp.consumed => {
                let dy = match delta {
                    MouseScrollDelta::LineDelta(_, y) => y as f64,
                    MouseScrollDelta::PixelDelta(p) => p.y / 60.0,
                };
                l.cam.zoom_at(l.cursor, (dy * 0.15).exp());
            }
            WindowEvent::RedrawRequested => {
                l.frame(el, &mut self.opts);
                return;
            }
            _ => {}
        }
        l.window.request_redraw();
    }

    fn about_to_wait(&mut self, el: &ActiveEventLoop) {
        let Some(l) = self.live.as_mut() else { return };
        // 静止时不刷新；egui 要求的重绘时间到了（光标闪烁）才画。
        match l.next_repaint {
            Some(t) if t <= Instant::now() => l.window.request_redraw(),
            Some(t) => el.set_control_flow(ControlFlow::WaitUntil(t)),
            None => el.set_control_flow(ControlFlow::Wait),
        }
    }
}

impl Live {
    fn frame(&mut self, el: &ActiveEventLoop, opts: &mut Options) {
        if let Some(a) = self.auto.as_mut()
            && let Some((w, h)) = a.step(&mut self.cam)
        {
            let _ = self.window.request_inner_size(LogicalSize::new(w, h));
        }
        let (w, h) = self.gpu.size();
        let logical_h = h as f64 / self.cam.dpr;

        // egui 先跑：这样侧栏能用到本帧的焦点状态。
        let raw = self.egui.take_egui_input(&self.window);
        let ctx = self.egui.egui_ctx().clone();
        let r = sidebar::rects(logical_h).input;
        let out = ctx.run_pass(raw, |ctx| {
            egui::Area::new(egui::Id::unique("chat_input"))
                .fixed_pos(egui::pos2(r.x0 as f32, r.y0 as f32))
                .show(ctx, |ui| {
                    let edit = egui::TextEdit::multiline(&mut self.draft)
                        .frame(egui::Frame::NONE)
                        .margin(egui::Margin::ZERO);
                    self.focused = ui.add_sized([r.width() as f32, r.height() as f32], edit).has_focus();
                });
            if let Some(o) = opts.overlay.as_mut() {
                o(ctx, &self.cam);
            }
        });
        self.egui.handle_platform_output(&self.window, out.platform_output);
        let prims = ctx.tessellate(out.shapes, out.pixels_per_point);
        let egui = EguiFrame { prims, textures: out.textures_delta, ppp: out.pixels_per_point };

        let mouse = Point::new(self.cursor.x / self.cam.dpr, self.cursor.y / self.cam.dpr);
        let st = sidebar::State {
            input_focused: self.focused,
            send_hover: sidebar::rects(logical_h).send.contains(mouse),
        };
        self.scene.reset();
        self.board.paint(&mut self.scene, &self.cam, w as f64, h as f64);
        self.sidebar.paint(&mut self.scene, logical_h, self.cam.dpr, st);

        let finished = self.auto.as_ref().is_some_and(Auto::done);
        if finished && let Some(path) = &opts.shot {
            let tex = readback::target(self.gpu.device(), w, h, self.gpu.format());
            self.gpu.draw(&self.scene, egui, &tex.create_view(&Default::default()));
            let px = readback::read(self.gpu.device(), self.gpu.queue(), &tex);
            readback::save_png(path, w, h, &px);
        } else {
            self.gpu.present(&self.scene, egui);
        }

        if let Some(a) = self.auto.as_ref().filter(|_| finished) {
            let (fps, p95) = a.stats();
            let (log_err, log_warn) = logcount::counts();
            let gpu_err = self.gpu.errors.load(std::sync::atomic::Ordering::Relaxed);
            println!(
                "frames={} avg_fps={fps:.0} p95_ms={p95:.1} wgpu_errors={gpu_err} log_errors={log_err} log_warnings={log_warn}",
                a.frame
            );
            el.exit();
            return;
        }
        let delay = out.viewport_output.get(&egui::ViewportId::ROOT).map(|v| v.repaint_delay);
        self.next_repaint = match delay {
            _ if self.auto.is_some() => Some(Instant::now()),
            Some(d) if d < std::time::Duration::from_secs(60) => Some(Instant::now() + d),
            _ => None,
        };
        if self.auto.is_some() {
            self.window.request_redraw();
        }
    }
}
