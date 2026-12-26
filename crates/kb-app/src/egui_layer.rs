//! egui 只做文字输入（architecture.md 第 1 节第 2 条决定）：这里管 egui-winit 的状态（键盘、输入法）、
//! 样式（透明、无边框，看不出是 egui）、和每帧"跑一遍界面 → 三角化"。画到屏幕在 surface.rs。
//! 做法来自实验 8.2（spikes/ime）。

use egui::{Color32, FontData, FontDefinitions, FontFamily, Stroke};
use std::time::Duration;
use winit::{
    event::{ElementState, WindowEvent},
    keyboard::{Key, KeyCode, NamedKey, PhysicalKey},
    window::Window,
};

/// egui 这一帧要画的东西（已经三角化）。
pub struct EguiFrame {
    pub prims: Vec<egui::ClippedPrimitive>,
    pub textures: egui::TexturesDelta,
    pub ppp: f32,
}

pub struct Egui {
    state: egui_winit::State,
    ctrl: bool,
    alt: bool,
    shift: bool,
}

impl Egui {
    pub fn new(window: &Window, theme: &kb_theme::Theme) -> Self {
        let ctx = egui::Context::default();
        style(&ctx);
        let state = egui_winit::State::new(ctx, egui::ViewportId::ROOT, window, Some(window.scale_factor() as f32), None, None);
        let me = Self { state, ctrl: false, alt: false, shift: false };
        me.look(theme);
        me
    }

    /// 主题里 egui 也要跟的：光标闪烁的亮 / 灭时长和编辑页同一份（[ui.page_edit] blink）。egui 自己按它请求重画（只在切换时）。
    pub fn look(&self, theme: &kb_theme::Theme) {
        let [on, off] = theme.ui.page_edit.blink.map(|ms| ms / 1000.0);
        self.ctx().all_styles_mut(|s| {
            let c = &mut s.visuals.text_cursor;
            (c.blink, c.on_duration, c.off_duration) = (off > 0.0, on, off);
        });
    }

    pub fn ctx(&self) -> &egui::Context {
        self.state.egui_ctx()
    }

    /// 把窗口事件交给 egui；返回 egui 的事件结果（是否吃掉、是否需要重画）。
    /// Windows 中文输入法激活时，部分输入法会把带 Ctrl 的组合键报成 `NamedKey::Process`，egui-winit 会直接过滤掉；
    /// 这里对 Ctrl+C/X/V/A 按物理键补发对应的 egui 事件，保证复制 / 剪切 / 粘贴 / 全选不被输入法吞掉。
    pub fn on_event(&mut self, window: &Window, event: &WindowEvent) -> egui_winit::EventResponse {
        match event {
            WindowEvent::ModifiersChanged(m) => {
                let s = m.state();
                self.ctrl = if cfg!(target_os = "macos") { s.super_key() } else { s.control_key() };
                self.alt = s.alt_key();
                self.shift = s.shift_key();
            }
            WindowEvent::Focused(false) => {
                (self.ctrl, self.alt, self.shift) = (false, false, false);
            }
            WindowEvent::KeyboardInput { event: ke, is_synthetic: false, .. }
                if cfg!(target_os = "windows")
                    && ke.state == ElementState::Pressed
                    && ke.logical_key == Key::Named(NamedKey::Process)
                    && self.ctrl
                    && !self.alt
                    && !self.shift =>
            {
                let pushed = match ke.physical_key {
                    PhysicalKey::Code(KeyCode::KeyC) => Some(egui::Event::Copy),
                    PhysicalKey::Code(KeyCode::KeyX) => Some(egui::Event::Cut),
                    PhysicalKey::Code(KeyCode::KeyV) => crate::paste::read_text()
                        .map(|t| t.replace("\r\n", "\n"))
                        .filter(|t| !t.is_empty())
                        .map(egui::Event::Paste),
                    PhysicalKey::Code(KeyCode::KeyA) => Some(egui::Event::Key {
                        key: egui::Key::A,
                        physical_key: Some(egui::Key::A),
                        pressed: true,
                        repeat: false,
                        modifiers: egui::Modifiers::COMMAND,
                    }),
                    _ => None,
                };
                if let Some(ev) = pushed {
                    self.state.egui_input_mut().events.push(ev);
                    return egui_winit::EventResponse { repaint: true, consumed: self.ctx().egui_wants_keyboard_input() };
                }
            }
            _ => {}
        }
        self.state.on_window_event(window, event)
    }

    /// 跑一遍界面。返回要画的东西，和"多久后需要再画一帧"（光标闪烁等；None = 不用）。
    /// cursor：kb-ui 这一帧要的指针（样子、是不是正拖着），和 egui 自己要的合成一个再设（cursor.rs）。
    /// keep：白板上正开着的就地编辑占的那块（egui 的点，上一帧画的位置；edit_press.rs）：按在里面不放焦点（`press_blur`）。
    pub fn run(&mut self, window: &Window, cursor: (kb_ui::Cursor, bool), keep: Option<egui::Rect>, mut ui: impl FnMut(&egui::Context)) -> (EguiFrame, Option<Duration>) {
        let raw = self.state.take_egui_input(window);
        let ctx = self.ctx().clone();
        let mut out = ctx.run_pass(raw, |ctx| {
            press_blur(ctx, keep);
            ui(ctx)
        });
        // 所有 CopyText 统一走带重试的系统剪贴板写入（paste::copy_text），写入成功则移出命令队列避免同帧二次抢占；
        // 写入失败时留给 egui-winit 兜底。
        out.platform_output.commands.retain(|cmd| match cmd {
            egui::OutputCommand::CopyText(text) => !crate::paste::copy_text(text),
            _ => true,
        });
        out.platform_output.cursor_icon = crate::cursor::resolve(cursor.0, cursor.1, out.platform_output.cursor_icon);
        self.state.handle_platform_output(window, out.platform_output);
        let again = out.viewport_output.get(&egui::ViewportId::ROOT).map(|v| v.repaint_delay).filter(|d| *d < Duration::from_secs(60));
        let prims = ctx.tessellate(out.shapes, out.pixels_per_point);
        (EguiFrame { prims, textures: out.textures_delta, ppp: out.pixels_per_point }, again)
    }
}

/// 焦点规则（全程序只此一处）：egui 自己"点到外面放焦点"关掉——它在松手那帧放，双击建卡的第二下松手、按在卡的内边距上都会把正在写的卡收掉；
/// 改成按下那一刻由 `press_blur` 放。白板上的就地编辑什么时候结束不归焦点管，归按下的归属（edit_press.rs）。
pub(crate) fn focus_rules(ctx: &egui::Context) {
    ctx.options_mut(|o| o.input_options.surrender_focus_on = egui::SurrenderFocusOn::Never);
}

/// 这一趟里有按下（左右键）落在持焦输入框自己和 keep 以外：放掉焦点。放在这一趟开头（不在事件到达时），持焦的框这一趟照常看得到 `lost_focus`，
/// 聊天框、搜索框、设置、改名这些"点到外面就收"的框靠它收尾（`ending`）。
pub(crate) fn press_blur(ctx: &egui::Context, keep: Option<egui::Rect>) {
    let Some(id) = ctx.memory(|m| m.focused()) else { return };
    let mine = ctx.read_response(id).map(|r| r.rect);
    let inside = |p: egui::Pos2| mine.is_some_and(|r| r.contains(p)) || keep.is_some_and(|r| r.contains(p));
    let away = ctx.input(|i| {
        i.events.iter().any(|e| matches!(e, egui::Event::PointerButton { pos, button: egui::PointerButton::Primary | egui::PointerButton::Secondary, pressed: true, .. } if !inside(*pos)))
    });
    if away {
        blur(ctx);
    }
}

/// 离屏跑真实输入控件，第一帧定区域、再画稳定后的文字。保留每帧的字体纹理增量。
#[cfg(feature = "shots")]
pub fn offscreen(size: [u32; 2], d: f32, mut draw: impl FnMut(&egui::Context)) -> EguiFrame {
    let ctx = egui::Context::default();
    style(&ctx);
    let mut raw = egui::RawInput {
        screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(size[0] as f32, size[1] as f32) / d)),
        time: Some(0.0),
        ..Default::default()
    };
    raw.viewports.entry(egui::ViewportId::ROOT).or_default().native_pixels_per_point = Some(d);
    let mut out = ctx.run_pass(raw.clone(), &mut draw);
    raw.time = Some(0.25);
    out.append(ctx.run_pass(raw, draw));
    EguiFrame { prims: ctx.tessellate(out.shapes, out.pixels_per_point), textures: out.textures_delta, ppp: out.pixels_per_point }
}

/// 输入框去掉默认外观：透明底、无边框；颜色在编辑时由卡片样式给。
fn style(ctx: &egui::Context) {
    load_cjk_font(ctx);
    focus_rules(ctx);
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

/// 输入框和画出来的字同一种：程序自带的楷体（kb_text::fonts::KAI，和主题 font_ui 的 "PB Kai" 同两份）。
/// 普通字重用 Proportional，500 及以上用 MEDIUM 这一族；自带楷体只裁了常用字，缺的字按系统中文字体补：Windows 是微软雅黑（ttc 第 1 号是 "Microsoft YaHei UI"），
/// macOS 是苹方（ttc 第 0 号），找不到苹方再试华文黑体。
fn load_cjk_font(ctx: &egui::Context) {
    let mut defs = FontDefinitions::default();
    let candidates: &[(&str, u32)] = if cfg!(windows) {
        &[(r"C:\Windows\Fonts\msyh.ttc", 1)]
    } else {
        &[("/System/Library/Fonts/PingFang.ttc", 0), ("/System/Library/Fonts/STHeiti Medium.ttc", 0), ("/Library/Fonts/Arial Unicode.ttf", 0)]
    };
    let fallback = candidates.iter().find_map(|(path, index)| std::fs::read(path).ok().map(|b| (b, *index))).map(|(bytes, index)| {
        let mut data = FontData::from_owned(bytes);
        data.index = index;
        defs.font_data.insert("yahei".into(), data.into());
        "yahei".to_string()
    });
    for (name, bytes) in [("kai", kb_text::fonts::KAI[0]), ("kai-medium", kb_text::fonts::KAI[1])] {
        defs.font_data.insert(name.into(), FontData::from_static(bytes).into());
    }
    let chain = |first: &str| std::iter::once(first.to_string()).chain(fallback.clone());
    for (fam, first) in [(FontFamily::Proportional, "kai"), (FontFamily::Monospace, "kai"), (FontFamily::Name(MEDIUM.into()), "kai-medium")] {
        let list = defs.families.entry(fam).or_default();
        for (i, f) in chain(first).enumerate() {
            list.insert(i, f);
        }
    }
    ctx.set_fonts(defs);
}

const MEDIUM: &str = "medium";

/// 字号 size（点）、字重 weight 对应的 egui 字体：和画出来的字同一份楷体、同一档字重。
fn font(size: f32, weight: f32) -> egui::FontId {
    let family = if weight >= 500.0 { FontFamily::Name(MEDIUM.into()) } else { FontFamily::Proportional };
    egui::FontId::new(size, family)
}

/// 在 pos（egui 的点）放一个只打字的区域：字的颜色、光标、选区都用 ink，字号 size（点）、字重 weight 同画出来的那段字。
/// 卡片编辑框（edit.rs）和一行高的输入框（line_field）共用：框都由别处画好，egui 只把字打在上面。
pub fn field<R>(ctx: &egui::Context, name: &str, pos: [f32; 2], ink: [f32; 4], size: f32, weight: f32, add: impl FnOnce(&mut egui::Ui) -> R) -> R {
    let ink = color32(ink);
    egui::Area::new(egui::Id::unique(name))
        .fixed_pos(egui::pos2(pos[0], pos[1]))
        .constrain(false)
        .show(ctx, |ui| {
            let v = ui.visuals_mut();
            v.override_text_color = Some(ink);
            v.text_cursor.stroke.color = ink;
            v.selection.bg_fill = ink.gamma_multiply(0.25);
            v.selection.stroke = Stroke::NONE;
            ui.style_mut().override_font_id = Some(font(size, weight));
            add(ui)
        })
        .inner
}

/// 在 kb-ui 画好的框 rect（物理像素）里垂直居中放一行高的输入区域；字号和颜色取主题部件 part（聊天栏 "input"、搜索浮层 "search_input"）的 title。
/// 聊天栏（chat/input.rs）和搜索浮层（search_overlay.rs）共用。
pub fn line_field(ctx: &egui::Context, name: &str, rect: kb_scene::draw::Rect, theme: &kb_theme::Theme, dpr: f32, part: &str, add: impl FnOnce(&mut egui::Ui, [f32; 2]) -> egui::Response) -> egui::Response {
    let t = theme.ui_style(part, &[]).title;
    let line = t.line(1.0);
    let r = rect.map(|v| v / dpr);
    let y = (r[1] + r[3] - line) / 2.0;
    field(ctx, name, [r[0], y], t.color.0, t.size, t.weight, |ui| add(ui, [(r[2] - r[0]).max(1.0), line]))
}

/// 无框、无内边距的输入框：文字正好落在别处画好的位置上。
/// 标题输入框没字时的提示：主题的"无标题"，字色乘它的透明度（规则只在 kb-theme untitled.rs）。打字后 egui 自己收起提示。
pub fn untitled_hint(theme: &kb_theme::Theme, ink: [f32; 4]) -> egui::RichText {
    let (text, fade) = theme.shown_title("");
    egui::RichText::new(text).color(color32([ink[0], ink[1], ink[2], ink[3] * fade]))
}

pub fn bare(t: egui::TextEdit<'_>) -> egui::TextEdit<'_> {
    t.frame(egui::Frame::NONE).margin(egui::Margin::ZERO)
}

/// 单行框怎么收尾：Commit = 写完（存了收尾，打过的字不丢），Keep = 还在打。放弃的收尾没有：Esc、回车、Tab、点到外面都是存。
#[derive(PartialEq)]
pub enum Ending {
    Keep,
    Commit,
}

/// 这一帧按了 Esc（仅当当前输入框持有焦点或刚因按键失焦时生效，避免穿透）。
/// 只管"写完就存"的框（卡片、批注、格子、页名、密钥）；搜索框的 Esc 是关浮层、闪卡搜索是清空，那是别的动作。
pub fn esc_focused(ctx: &egui::Context, focused: bool) -> bool {
    focused && ctx.input(|i| i.key_pressed(egui::Key::Escape))
}

/// 单行框的收尾键规则（全程序只此一处）：Esc、回车、Tab、点到外面（框失了焦：按下时 `press_blur` 放的）都是存。
/// 白板上的就地编辑（批注、格子、区域名）按在自己那块里不失焦，按到外面由白板收口（edit_press.rs），走的也是这条。
pub fn ending(ctx: &egui::Context, resp: &egui::Response) -> Ending {
    if esc_focused(ctx, resp.has_focus() || resp.lost_focus()) || resp.lost_focus() { Ending::Commit } else { Ending::Keep }
}

/// 就地改一行字的缓冲区：开始时的原文、此刻的字、"刚打开"标记。批注、区域名、表格格子、日程项共用，
/// 调用方只管放哪（`field` / `line_field`）、字多大、写完变成什么请求。
pub struct LineEdit {
    pub was: String,
    pub text: String,
    /// 刚进入编辑：第一帧把光标放进去（`select` 时整段选中，直接打字就换掉原文）。
    fresh: bool,
    select: bool,
}

impl LineEdit {
    pub fn new(was: impl Into<String>) -> Self {
        let was = was.into();
        Self { text: was.clone(), was, fresh: true, select: false }
    }

    /// 打开时整段选中原文。
    pub fn selecting(mut self) -> Self {
        self.select = true;
        self
    }

    /// 放一个单行输入框（无框、无边距）占 size；style 给它加上这一处特有的样子（对齐、底色、提示字）。
    pub fn edit(&mut self, ui: &mut egui::Ui, size: [f32; 2], name: &str, style: impl FnOnce(egui::TextEdit<'_>) -> egui::TextEdit<'_>) -> egui::Response {
        ui.add_sized(size, style(bare(egui::TextEdit::singleline(&mut self.text))).id(egui::Id::unique(name)))
    }

    /// 抢焦点（只第一帧）并按收尾键规则（`ending`）说写完没有。刚进来那一帧不算收尾：
    /// 焦点还没到手，上一项的回车、点下去的那一下还在这一帧里。
    pub fn end(&mut self, ctx: &egui::Context, resp: &egui::Response) -> Ending {
        let first = self.fresh;
        if first && self.select {
            use egui::text::{CCursor, CCursorRange};
            let mut st = egui::TextEdit::load_state(ctx, resp.id).unwrap_or_default();
            st.cursor.set_char_range(Some(CCursorRange::two(CCursor::new(0), CCursor::new(self.text.chars().count()))));
            st.store(ctx, resp.id);
        }
        focus_once(resp, &mut self.fresh);
        if first { Ending::Keep } else { ending(ctx, resp) }
    }

    /// 清空缓冲区并回到"刚打开"（日程页回车后接着写下一项）。
    pub fn restart(&mut self) {
        self.text.clear();
        self.fresh = true;
    }
}

/// 抢键盘焦点（全程序 `request_focus` 只在这里和 page_keys.rs，check-rules R29）。
pub fn grab(resp: &egui::Response) {
    resp.request_focus();
}

/// 清掉 egui 的键盘焦点和方向移焦（编辑页 / 聚焦看接管键盘时，防止 Tab / 方向键把焦点挪进聊天输入框）。
pub fn blur(ctx: &egui::Context) {
    ctx.memory_mut(|m| {
        if let Some(id) = m.focused() {
            m.surrender_focus(id);
        }
        m.move_focus(egui::FocusDirection::None);
    });
}

/// 刚打开的那一帧抢一次焦点，flag 随即放下。
pub fn focus_once(resp: &egui::Response, fresh: &mut bool) {
    if std::mem::take(fresh) {
        grab(resp);
    }
}

pub fn color32(c: [f32; 4]) -> Color32 {
    let b = |v: f32| (v.clamp(0.0, 1.0) * 255.0).round() as u8;
    Color32::from_rgba_unmultiplied(b(c[0]), b(c[1]), b(c[2]), b(c[3]))
}
