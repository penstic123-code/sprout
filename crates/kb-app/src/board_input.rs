//! 白板的输入路由：键盘（盖层页、播放、编辑页、白板快捷键各管各的一段）、鼠标、滚轮、触笔、拖入文件；返回要不要再画一帧。


use kb_ui::Layer;
use winit::{
    event::{ElementState, MouseButton, MouseScrollDelta, TouchPhase, WindowEvent},
    keyboard::{Key, NamedKey},
};

use crate::{
    board_page::BoardPage,
    ops::Request,
    page::{Cx, Page},
};

impl BoardPage {
    /// 输入路由：返回要不要再画一帧。
    pub(crate) fn input(&mut self, cx: &mut Cx, event: &WindowEvent, consumed: bool) -> bool {
        let Some(l) = cx.live.as_deref_mut() else { return false };
        // 鼠标落在 kb-ui 某一层登记过的地方（上一帧的命中表）：按下、滚轮、触笔都不给白板。
        let on_ui = l.cursor.is_some_and(|p| self.ui.top([p[0] as f32, p[1] as f32]) != Layer::BASE);
        let theme = cx.theme;
        // 白板上的任何输入（滚轮、点、键盘；聊天栏打字不算）停跟 AI 演示这一轮剩下的部分（design/ai-demo.md「镜头跟随」）。
        let typing_chat = l.egui.ctx().egui_wants_keyboard_input();
        match event {
            WindowEvent::MouseWheel { .. } | WindowEvent::MouseInput { state: ElementState::Pressed, .. } if !consumed && !on_ui => self.ai.stop(),
            WindowEvent::KeyboardInput { .. } if !typing_chat => self.ai.stop(),
            _ => {}
        }
        match event {
            // Esc 不在这里处理：记进 kb-ui 的输入，画那一帧时由部件先用、没人用才轮到 `escape`（escape.rs）。
            WindowEvent::KeyboardInput { event, .. } if event.state == ElementState::Pressed && event.logical_key == Key::Named(NamedKey::Escape) && !typing_chat && !self.wants_text_input() => return true,
            WindowEvent::Focused(false) => {
                self.release_held();
                return true;
            }
            // 搜索浮层开着时独占全部键盘输入（即使搜索框失焦也不穿透 Delete / N / F / Ctrl+Z / Esc 到底层盖层页或白板）。
            WindowEvent::KeyboardInput { .. } if self.search.open => return true,
            // 盖层页开着（沉浸编辑页没盖在它上面）：键盘只给最上面那页，白板的快捷键一个都不管；Esc 在页里退一步，能撤的页留着撤销 / 重做。
            WindowEvent::KeyboardInput { event, .. } if !self.page.zen() && self.covers() => {
                if event.state == ElementState::Pressed && !l.egui.ctx().egui_wants_keyboard_input()
                    && let Some(o) = self.overlays.top()
                {
                    match &event.logical_key {
                        Key::Character(c) if l.ctrl && matches!(c.to_ascii_lowercase().as_str(), "f" | "k") => {
                            self.search.show(self.overlays.recall.open);
                        }
                        Key::Character(c) if l.ctrl && !l.shift && c.eq_ignore_ascii_case("z") && o.undo_own() => {}
                        Key::Character(c) if o.undo() => {
                            if let Some(r) = undo_key(c, l.ctrl, l.shift) {
                                cx.out.send(r);
                            }
                        }
                        _ => {}
                    }
                }
            }
            // 播放开着（上面没开聚焦看、编辑页）：键盘只给播放——左右换卡、Home / End 到头、回车开中间那张、↑ 退出子框、Esc 退一步；白板的快捷键一个都不管。
            WindowEvent::KeyboardInput { event, .. } if event.state == ElementState::Pressed && self.play_view.active() && !self.focus.active() && !self.page.zen() => {
                match &event.logical_key {
                    Key::Named(NamedKey::ArrowLeft) => self.play_view.step(-1),
                    Key::Named(NamedKey::ArrowRight) => self.play_view.step(1),
                    Key::Named(NamedKey::Home) => self.play_view.step(i32::MIN),
                    Key::Named(NamedKey::End) => self.play_view.step(i32::MAX),
                    Key::Named(NamedKey::ArrowUp) => _ = self.play_view.up(),
                    Key::Named(NamedKey::Enter) => self.play_view.open_current(cx.snap, theme),
                    _ => return false,
                }
            }
            // 沉浸编辑页上 Ctrl+V（仅当聊天框等 egui 输入框未持焦时）：字由 egui 贴（page_keys.rs），剪贴板里的图片、文件交命令线程读，回来插进这张纸（drop_in.rs）。
            WindowEvent::KeyboardInput { event, .. }
                if self.page.zen() && !l.egui.ctx().egui_wants_keyboard_input() && event.state == ElementState::Pressed && l.ctrl && !l.shift && matches!(&event.logical_key, Key::Character(c) if c.eq_ignore_ascii_case("v")) =>
            {
                // 按下时读一次剪贴板：有图片 / 文件就只贴它们，egui 同时给的文字那份丢掉（page_typing.rs `keys`）。
                if crate::paste::holds_media() {
                    self.page.drop_text_paste();
                    cx.out.send(Request::Paste);
                }
            }
            // 正在页上打字：键盘全归编辑页（egui 那一趟交给 page_keys.rs），白板的快捷键一个都不管。
            WindowEvent::KeyboardInput { event, .. } if event.state == ElementState::Pressed && !l.egui.ctx().egui_wants_keyboard_input() && !self.card_editing() && !self.page.typing() && !self.focus.typing() => {
                // 沉浸编辑页、聚焦看开着：白板退下了（或盖着罩子），它的快捷键不管。
                let zen = self.page.zen() || self.focus.active();
                // Delete / Backspace：删选中的卡和区域（浮条"⋯ › 删除"同一件事）。编辑、聚焦时不删。
                if matches!(event.logical_key, Key::Named(NamedKey::Delete | NamedKey::Backspace)) {
                    if !zen && self.editing.is_none() && !self.spot.active() {
                        self.delete_selected(cx);
                    }
                    return false;
                }
                if event.logical_key == Key::Named(NamedKey::Enter) {
                    if !zen && self.editing.is_none() {
                        self.open_selected(cx);
                    }
                    return false;
                }
                if l.alt && !l.ctrl && event.logical_key == Key::Named(NamedKey::ArrowLeft) {
                    if !zen && self.editing.is_none() {
                        self.go_back(cx);
                    }
                    return false;
                }
                let Key::Character(c) = &event.logical_key else { return false };
                if let Some(r) = undo_key(c, l.ctrl, l.shift) {
                    self.undo(cx.snap, cx.out, r);
                    return true;
                }
                match (c.to_ascii_lowercase().as_str(), l.ctrl, l.shift) {
                    ("n", true, _) if l.alt => self.new_paper = true,
                    _ if zen => return false,
                    ("f" | "k", true, _) => self.search.show(self.overlays.recall.open),
                    ("l", true, _) => self.arrange(cx),
                    ("v", true, _) => _ = cx.out.send(Request::Paste),
                    ("f", false, _) => self.toggle_focus(cx),
                    ("n", false, _) if !l.alt => self.new_card(cx),
                    ("i", false, _) => self.tray.toggle(),
                    ("p", false, _) => self.play_selected(cx),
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
                // 正在横向拖动白板录音卡波形条：持续跳转播放进度，不触发画布拖动。
                if let Some((src, rect, secs)) = self.scrub.clone()
                    && let Some(root) = l.surface.root.as_deref()
                {
                    let frac = ((p[0] as f32 - rect[0]) / (rect[2] - rect[0]).max(1.0)).clamp(0.0, 1.0);
                    self.player.seek_file(root, &src, frac, secs);
                    l.window.request_redraw();
                    return true;
                }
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
                        // 点到输入框外面：先保存当前编辑，再照常处理这一下点击；按在正编辑的这张卡自己身上（边、空隙）不收口：
                        // 收口会把还空着的新卡删掉，接着的拖动就拖在一张没了的卡上。编辑跟着卡走，不打断打字。
                        if !self.on_editing_card(l) {
                            self.finish_edit(cx);
                        }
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
            // 选白板的弹层或地图下拉开着：滚轮只归它（kb-ui 那份输入照样收得到），白板不跟着缩放。
            WindowEvent::MouseWheel { .. } if self.popup_open() => {}
            WindowEvent::MouseWheel { delta, .. }
                if self.float_windows.has_any() && l.cursor.is_some_and(|at| self.float_windows.wants_wheel(at)) =>
            {
                let notches = match delta {
                    MouseScrollDelta::LineDelta(_, y) => *y as f64,
                    MouseScrollDelta::PixelDelta(p) => p.y / 120.0,
                };
                if let Some(at) = l.cursor
                    && self.float_windows.wheel(at, notches, theme)
                {
                    return true;
                }
                return consumed;
            }
            // 打字的卡上滚轮：egui 的输入框把滚轮当成自己的（consumed），白板照样缩放；卡里的字不靠滚轮翻（卡随字长高）。
            // 滚轮（整格 LineDelta）= 缩放；触控板双指滑动（像素 PixelDelta）= 平移，捏合 = 绕光标缩放（Mac 触控板的习惯）。
            WindowEvent::MouseWheel { delta: MouseScrollDelta::PixelDelta(p), .. } if (!consumed || self.on_editing_card(l)) && !on_ui => {
                l.stage.camera.cancel();
                l.stage.view.pan = [l.stage.view.pan[0] + p.x, l.stage.view.pan[1] + p.y];
            }
            WindowEvent::MouseWheel { delta: MouseScrollDelta::LineDelta(_, y), .. } if (!consumed || self.on_editing_card(l)) && !on_ui => {
                let v = &theme.view;
                let at = l.cursor.unwrap_or([l.stage.view.size[0] / 2.0, l.stage.view.size[1] / 2.0]);
                l.stage.camera.zoom_by(&mut l.stage.view, at, (f64::from(*y) * v.wheel).exp(), [v.zoom_min, v.zoom_max], theme.spring("zoom"));
            }
            WindowEvent::PinchGesture { delta, .. } if !consumed && !on_ui => {
                let v = &theme.view;
                let at = l.cursor.unwrap_or([l.stage.view.size[0] / 2.0, l.stage.view.size[1] / 2.0]);
                l.stage.camera.cancel();
                l.stage.view.zoom_at(at, (1.0 + delta).max(0.05), [v.zoom_min, v.zoom_max]);
            }
            // 聚焦看 / 编辑页走 page_keys.rs 直接读 egui 原始事件，egui 的 consumed 为 false，键盘和输入法必须立刻重画，否则打字要等光标闪烁定时器才上屏。
            WindowEvent::KeyboardInput { .. } | WindowEvent::Ime(_) => {}
            _ => return consumed,
        }
        true
    }

    /// 指针此刻是不是按在正编辑的那张卡上（卡的矩形来自上一帧的命中表）。
    /// 卡内编辑进行中：键盘归编辑框，白板快捷键一个都不管（编辑框被缩没、拖出屏时 egui 失焦，字母也不会变成快捷键；那时 `edit::show` 收口）。
    pub(crate) fn card_editing(&self) -> bool {
        matches!(self.editing, Some(crate::edit::Editing::Card(_)))
    }

    /// 窗口失焦：所有"按住"态一处清掉（平移、手势、墨迹、音频擦洗），否则松手事件丢了就卡在按住里。
    fn release_held(&mut self) {
        self.pan = None;
        self.gesture.cancel();
        self.sketch.live = None;
        self.scrub = None;
    }

    pub(crate) fn on_editing_card(&self, l: &crate::window::Live) -> bool {
        let Some(p) = l.cursor else { return false };
        l.stage.board.index().top(p.map(|v| v as f32)).is_some_and(|top| self.editing.as_ref().is_some_and(|e| e.is_card(top)))
    }

    /// 点右上缩放百分比：以窗口中心缩回 100%（走同一条平滑缩放）。
    pub(crate) fn reset_zoom(&mut self, cx: &mut Cx) {
        let Some(l) = cx.live.as_deref_mut() else { return };
        let v = &cx.theme.view;
        let at = [l.stage.view.size[0] / 2.0, l.stage.view.size[1] / 2.0];
        let back = 1.0 / l.stage.view.zoom;
        l.stage.camera.zoom_by(&mut l.stage.view, at, back, [v.zoom_min, v.zoom_max], cx.theme.spring("zoom"));
    }

    /// 键盘 - / +：以窗口中心缩放一下（`[view] key`），和滚轮共用上下限与平滑弹簧。
    fn zoom_key(&mut self, cx: &mut Cx, dir: f64) {
        let Some(l) = cx.live.as_deref_mut() else { return };
        let v = &cx.theme.view;
        let at = [l.stage.view.size[0] / 2.0, l.stage.view.size[1] / 2.0];
        l.stage.camera.zoom_by(&mut l.stage.view, at, (dir * v.key).exp(), [v.zoom_min, v.zoom_max], cx.theme.spring("zoom"));
    }
}

/// Ctrl+Z 撤销，Ctrl+Shift+Z / Ctrl+Y 重做（白板和能撤的盖层页共用）。
fn undo_key(c: &str, ctrl: bool, shift: bool) -> Option<Request> {
    match (c.to_ascii_lowercase().as_str(), ctrl, shift) {
        ("z", true, false) => Some(Request::Undo),
        ("z", true, true) | ("y", true, _) => Some(Request::Redo),
        _ => None,
    }
}
