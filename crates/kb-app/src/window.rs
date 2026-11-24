//! 窗口和事件：滚轮以鼠标为中心缩放，拖动平移，鼠标位置给白板做悬停；主题文件变了就重新加载。
//! 静止时不刷新：只有输入、主题变化、或白板说还有过渡在跑时才画下一帧。

use std::{
    sync::Arc,
    time::{Duration, Instant},
};

use kb_domain::Snapshot;
use kb_scene::{Board, Viewport};
use kb_theme::Theme;
use winit::{
    application::ApplicationHandler,
    dpi::LogicalSize,
    event::{ElementState, MouseButton, MouseScrollDelta, WindowEvent},
    event_loop::{ActiveEventLoop, ControlFlow, EventLoop, EventLoopProxy},
    window::{Window, WindowId},
};

use crate::{surface::Surface, themes::Files};

/// 后台线程发来的事件：主题文件变了。
struct ThemeChanged;

pub fn run(snap: Snapshot, files: Files, close_after: Option<f64>) {
    let el = EventLoop::<ThemeChanged>::with_user_event().build().expect("事件循环");
    let proxy = el.create_proxy();
    let theme = files.load().unwrap_or_else(|e| {
        eprintln!("主题有错，用内置主题: {e}");
        kb_theme::load(&[]).expect("内置主题")
    });
    let mut app = App { snap, files, theme, proxy, close_at: close_after.map(|s| Instant::now() + Duration::from_secs_f64(s)), live: None };
    el.run_app(&mut app).expect("运行失败");
}

struct App {
    snap: Snapshot,
    files: Files,
    theme: Theme,
    proxy: EventLoopProxy<ThemeChanged>,
    close_at: Option<Instant>,
    live: Option<Live>,
}

struct Live {
    window: Arc<Window>,
    surface: Surface,
    board: Board,
    view: Viewport,
    cursor: Option<[f64; 2]>,
    drag: Option<[f64; 2]>,
    start: Instant,
}

impl ApplicationHandler<ThemeChanged> for App {
    fn resumed(&mut self, el: &ActiveEventLoop) {
        if self.live.is_some() {
            return;
        }
        let attrs = Window::default_attributes().with_title("Knowledge Engine").with_inner_size(LogicalSize::new(1280.0, 800.0));
        let window = Arc::new(el.create_window(attrs).expect("建窗口"));
        let surface = Surface::new(window.clone());
        let [w, h] = surface.size();
        let mut view = Viewport { pan: [0.0, 0.0], zoom: self.theme.view.zoom_start, dpr: window.scale_factor(), size: [w as f64, h as f64] };
        view.center_on(crate::fake::center(&self.snap));
        let proxy = self.proxy.clone();
        kb_theme::watch(self.files.layers.clone(), move || {
            let _ = proxy.send_event(ThemeChanged);
        });
        let board = Board::new(&self.theme, view.zoom);
        self.live = Some(Live { window, surface, board, view, cursor: None, drag: None, start: Instant::now() });
    }

    fn user_event(&mut self, _: &ActiveEventLoop, _: ThemeChanged) {
        self.files.reload(&mut self.theme);
        if let Some(l) = &self.live {
            l.window.request_redraw();
        }
    }

    fn window_event(&mut self, el: &ActiveEventLoop, _: WindowId, event: WindowEvent) {
        let Some(l) = self.live.as_mut() else { return };
        match event {
            WindowEvent::CloseRequested => el.exit(),
            WindowEvent::Resized(s) => {
                l.surface.resize(s.width, s.height);
                l.view.size = [s.width as f64, s.height as f64];
            }
            WindowEvent::ScaleFactorChanged { scale_factor, .. } => l.view.dpr = scale_factor,
            WindowEvent::CursorMoved { position, .. } => {
                let p = [position.x, position.y];
                if let Some(prev) = l.drag {
                    l.view.pan = [l.view.pan[0] + p[0] - prev[0], l.view.pan[1] + p[1] - prev[1]];
                    l.drag = Some(p);
                }
                l.cursor = Some(p);
            }
            WindowEvent::CursorLeft { .. } => l.cursor = None,
            WindowEvent::MouseInput { state, button: MouseButton::Left, .. } => {
                l.drag = if state == ElementState::Pressed { l.cursor } else { None };
            }
            WindowEvent::MouseWheel { delta, .. } => {
                let notches = match delta {
                    MouseScrollDelta::LineDelta(_, y) => y as f64,
                    MouseScrollDelta::PixelDelta(p) => p.y / 120.0,
                };
                let v = &self.theme.view;
                let at = l.cursor.unwrap_or([l.view.size[0] / 2.0, l.view.size[1] / 2.0]);
                l.view.zoom_at(at, (notches * v.wheel).exp(), [v.zoom_min, v.zoom_max]);
            }
            WindowEvent::RedrawRequested => {
                let now = l.start.elapsed().as_secs_f64();
                // 拖动时不算悬停，免得一路掠过的卡片都闪一下。
                let cursor = l.cursor.filter(|_| l.drag.is_none()).map(|p| p.map(|v| v as f32));
                let frame = l.board.frame(&self.snap, &l.view, &self.theme, cursor, now);
                l.surface.present(&frame.list);
                if frame.animating {
                    l.window.request_redraw();
                }
                return;
            }
            _ => return,
        }
        l.window.request_redraw();
    }

    fn about_to_wait(&mut self, el: &ActiveEventLoop) {
        match self.close_at {
            Some(t) if Instant::now() >= t => el.exit(),
            Some(t) => el.set_control_flow(ControlFlow::WaitUntil(t)),
            None => el.set_control_flow(ControlFlow::Wait),
        }
    }
}
