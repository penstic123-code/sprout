//! egui 只做文字输入（architecture.md 第 1 节第 2 条决定）：这里管 egui-winit 的状态（键盘、输入法）、
//! 样式（透明、无边框，看不出是 egui）、和每帧"跑一遍界面 → 三角化"。画到屏幕在 surface.rs。
//! 做法来自实验 8.2（spikes/ime）。

use egui::{Color32, FontData, FontDefinitions, FontFamily, Stroke};
use std::time::Duration;
use winit::{event::WindowEvent, window::Window};

/// egui 这一帧要画的东西（已经三角化）。
pub struct EguiFrame {
    pub prims: Vec<egui::ClippedPrimitive>,
    pub textures: egui::TexturesDelta,
    pub ppp: f32,
}

pub struct Egui {
    state: egui_winit::State,
}

impl Egui {
    pub fn new(window: &Window) -> Self {
        let ctx = egui::Context::default();
        style(&ctx);
        let state = egui_winit::State::new(ctx, egui::ViewportId::ROOT, window, Some(window.scale_factor() as f32), None, None);
        Self { state }
    }

    pub fn ctx(&self) -> &egui::Context {
        self.state.egui_ctx()
    }

    /// 把窗口事件交给 egui；返回 egui 是否吃掉了它。
    pub fn on_event(&mut self, window: &Window, event: &WindowEvent) -> bool {
        self.state.on_window_event(window, event).consumed
    }

    /// 跑一遍界面。返回要画的东西，和"多久后需要再画一帧"（光标闪烁等；None = 不用）。
    pub fn run(&mut self, window: &Window, ui: impl FnMut(&egui::Context)) -> (EguiFrame, Option<Duration>) {
        let raw = self.state.take_egui_input(window);
        let ctx = self.ctx().clone();
        let out = ctx.run_pass(raw, ui);
        self.state.handle_platform_output(window, out.platform_output);
        let again = out.viewport_output.get(&egui::ViewportId::ROOT).map(|v| v.repaint_delay).filter(|d| *d < Duration::from_secs(60));
        let prims = ctx.tessellate(out.shapes, out.pixels_per_point);
        (EguiFrame { prims, textures: out.textures_delta, ppp: out.pixels_per_point }, again)
    }
}

/// 输入框去掉默认外观：透明底、无边框；颜色在编辑时由卡片样式给。
fn style(ctx: &egui::Context) {
    load_cjk_font(ctx);
    ctx.set_theme(egui::Theme::Light);
    ctx.all_styles_mut(|s| {
        let v = &mut s.visuals;
        v.extreme_bg_color = Color32::TRANSPARENT;
        v.text_edit_bg_color = Some(Color32::TRANSPARENT);
        // Windows 上 egui 默认把拼音画成"像选区"的老样式，改成下划线（design/spikes.md 输入法实验的检查项）。
        v.ime_composition.legacy_visuals = false;
        for w in [&mut v.widgets.inactive, &mut v.widgets.hovered, &mut v.widgets.active, &mut v.widgets.open] {
            w.bg_stroke = Stroke::NONE;
            w.bg_fill = Color32::TRANSPARENT;
            w.weak_bg_fill = Color32::TRANSPARENT;
        }
    });
}

/// egui 自带字体没有汉字，读系统的微软雅黑（ttc 第 1 号是 "Microsoft YaHei UI"）。
fn load_cjk_font(ctx: &egui::Context) {
    let Ok(bytes) = std::fs::read(r"C:\Windows\Fonts\msyh.ttc") else { return };
    let mut data = FontData::from_owned(bytes);
    data.index = 1;
    let mut defs = FontDefinitions::default();
    defs.font_data.insert("yahei".into(), data.into());
    for fam in [FontFamily::Proportional, FontFamily::Monospace] {
        defs.families.entry(fam).or_default().insert(0, "yahei".into());
    }
    ctx.set_fonts(defs);
}
