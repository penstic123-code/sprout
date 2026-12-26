//! 白板的输入路由：键盘（盖层页、播放、编辑页、白板快捷键各管各的一段）、鼠标、滚轮、触笔、拖入文件；返回要不要再画一帧。


use kb_ui::Layer;
use winit::{
    event::{ElementState, MouseButton, MouseScrollDelta, TouchPhase, WindowEvent},
    keyboard::{Key, KeyCode, NamedKey, PhysicalKey},
};

use crate::{
    board_page::BoardPage,
    ops::Request,
    page::{Cx, Page},
};

impl BoardPage {
    /// 盖层全遮住白板（阅读分屏模式下右侧活白板仍可交互，不算全遮）。
    fn board_covered(&mut self) -> bool {
        self.covers() && !(self.overlays.read.zen() && self.overlays.read.half())
    }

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
            // 拖动中的 Esc 要早于同一帧内的松手。其余 Esc 仍由 kb-ui / escape.rs 分层处理。
            WindowEvent::KeyboardInput { event, .. } if event.state == ElementState::Pressed && event.logical_key == Key::Named(NamedKey::Escape) => {
                if cx.chat.answer_drag.take().is_some() || self.cancel_drag(cx.nav) {
                    l.uin.cancel_drag();
                    return true;
                }
                if !typing_chat && !self.wants_text_input() { return true; }
            }
            WindowEvent::Focused(false) => {
                cx.chat.answer_drag = None;
                self.release_held(cx.nav);
                return true;
            }
            WindowEvent::KeyboardInput { event, .. } if self.space_pan && event.state == ElementState::Released && is_space(&event.logical_key) => {
                self.space_pan = false;
                self.pan = None;
                return true;
            }
            WindowEvent::KeyboardInput { event, .. }
                if event.state == ElementState::Pressed
                    && is_space(&event.logical_key)
                    && !typing_chat
                    && !self.wants_text_input()
                    && !self.search.open
                    && !self.board_covered()
                    && !self.play_view.active()
                    && self.editing.is_none() =>
            {
                self.space_pan = true;
                return true;
            }
            // 搜索浮层开着时独占全部键盘输入（即使搜索框失焦也不穿透 Delete / N / F / Ctrl+Z / Esc 到底层盖层页或白板）。
            WindowEvent::KeyboardInput { .. } if self.search.open => return true,
            // 窗口快捷键 Ctrl+Alt+N（不归聊天输入框时）：任意页面打开独立速记窗。
            WindowEvent::KeyboardInput { event, .. }
                if event.state == ElementState::Pressed && !event.repeat && !typing_chat && l.ctrl && l.alt && !l.shift
                    && (matches!(&event.logical_key, Key::Character(c) if c.eq_ignore_ascii_case("n"))
                        || (event.logical_key == Key::Named(NamedKey::Process) && event.physical_key == PhysicalKey::Code(KeyCode::KeyN))) =>
            {
                cx.open = Some(crate::page::Opens::Memo);
                return true;
            }
            WindowEvent::KeyboardInput { event, .. } if event.state == ElementState::Pressed && !typing_chat && !event.repeat
                && ((matches!(event.logical_key,Key::Named(NamedKey::Delete|NamedKey::Backspace)) && self.float_windows.image_key(true))
                 || (l.ctrl && matches!(&event.logical_key,Key::Character(c) if c.eq_ignore_ascii_case("c")) && self.float_windows.image_key(false))) => {
                l.window.request_redraw();
                return true;
            }
            WindowEvent::KeyboardInput { event, .. } if self.float_windows.active_card_front() && !self.float_windows.typing() && event.repeat && matches!(event.logical_key, Key::Named(NamedKey::Delete|NamedKey::Backspace))=>return true,
            // 卡片浮窗正面 Ctrl+V（仅当聊天框等 egui 输入框未持焦且卡片浮窗处于打字/正面态时）：字由 egui 贴，剪贴板里的图片/文件交命令线程读，回来插进这张卡。
            WindowEvent::KeyboardInput { event, .. }
                if self.float_windows.active_card_front()
                    && self.float_windows.typing()
                    && !typing_chat
                    && event.state == ElementState::Pressed
                    && l.ctrl
                    && !l.shift
                    && matches!(&event.logical_key, Key::Character(c) if c.eq_ignore_ascii_case("v")) =>
            {
                if crate::paste::holds_media() {
                    self.float_windows.drop_text_paste();
                    cx.out.send(Request::Paste(None));
                }
            }
            // 盖层页开着（且卡片浮窗未在打字）：键盘只给最上面那页，白板的快捷键一个都不管；Esc 在页里退一步，能撤的页留着撤销 / 重做。
            WindowEvent::KeyboardInput { event, .. } if !self.float_windows.typing() && self.covers() => {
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
            // 播放开着（上面没开浮窗）：键盘只给播放——左右换卡、Home / End 到头、回车开中间那张、↑ 退出子框、Esc 退一步；白板的快捷键一个都不管。
            WindowEvent::KeyboardInput { event, .. } if event.state == ElementState::Pressed && self.play_view.active() && !self.float_windows.has_any() => {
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
            // 正在卡片浮窗里打字：键盘全归卡片浮窗（egui 那一趟交给 page_keys.rs），白板的快捷键一个都不管。
            WindowEvent::KeyboardInput { event, is_synthetic: false, .. } if event.state == ElementState::Pressed && !typing_chat && !self.float_windows.typing() => {
                let busy = consumed || self.editing.is_some() || self.float_windows.armed()
                    || self.float_windows.has_any() || self.menu.is_open() || self.play_view.active();
                if let Some(tool) = tool_key(&event.logical_key, event.physical_key,
                    busy || self.spot.active() || self.space_pan, l.ctrl || l.alt || l.shift, event.repeat)
                {
                    self.select_tool();
                    match tool {
                        KeyCode::KeyV => {}
                        KeyCode::KeyN => self.new_card(cx),
                        KeyCode::KeyT | KeyCode::KeyB => {
                            if let Some((pos, _)) = self.board_cursor_world(cx) {
                                if tool == KeyCode::KeyT {
                                    self.create_at(cx, pos, Some(crate::canvas::TEXT), None);
                                } else {
                                    self.create_board_at(cx, pos);
                                }
                            }
                        }
                        _ => unreachable!(),
                    }
                    return true;
                }
                if !l.ctrl && !l.alt && !l.shift && self.editing.is_none() && !self.spot.active()
                    && !self.menu.is_open() && !self.float_windows.has_any() && !self.play_view.active()
                    && let Some(dir) = arrow_direction(&event.logical_key)
                {
                    return self.arrow(cx, dir);
                }
                let zen = false;
                // Delete / Backspace：删选中的卡和区域（浮条"⋯ › 删除"同一件事）。编辑、聚焦时不删。
                if matches!(event.logical_key, Key::Named(NamedKey::Delete | NamedKey::Backspace)) {
                    if !zen && self.editing.is_none() && !self.spot.active() {
                        self.delete_selected(cx);
                    }
                    return false;
                }
                if event.logical_key == Key::Named(NamedKey::Tab) {
                    if !zen && self.editing.is_none() && !self.spot.active()
                        && let Some(inst) = self.gesture.sel.single()
                        && cx.snap.instance(inst).is_some()
                        && !l.stage.board.is_frame(inst)
                    {
                        self.spawn_neighbor_card(cx, inst, true);
                        return true;
                    }
                    return false;
                }
                if event.logical_key == Key::Named(NamedKey::Enter) {
                    if !zen && self.editing.is_none() {
                        if l.alt && !l.ctrl && !l.shift && !self.spot.active() {
                            if let Some(inst) = self.gesture.sel.single()
                                && cx.snap.instance(inst).is_some()
                                && !l.stage.board.is_frame(inst)
                            {
                                self.spawn_neighbor_card(cx, inst, false);
                                return true;
                            }
                        } else if l.shift && !l.ctrl && !l.alt {
                            if let Some(inst) = self.gesture.sel.single()
                                && !l.stage.board.is_frame(inst)
                                && let Some(i) = cx.snap.instance(inst)
                            {
                                self.float_windows.peek(cx.snap, crate::float_window::Peek::Card(i.node));
                                return true;
                            }
                        } else {
                            self.open_selected(cx);
                        }
                    }
                    return false;
                }
                if l.alt && !l.ctrl && event.logical_key == Key::Named(NamedKey::ArrowLeft) {
                    if !zen && self.editing.is_none() {
                        self.go_back(cx);
                    }
                    return false;
                }
                // 文本编辑和输入法预编辑期间，不让单字母穿透到白板。
                if !l.ctrl && (busy || l.alt || event.repeat && !matches!(&event.logical_key, Key::Character(c) if matches!(c.as_str(), "-" | "=" | "+"))) {
                    return false;
                }
                let ch_owned;
                let c: &str = match &event.logical_key {
                    Key::Character(c) => c.as_str(),
                    // Windows 中文输入法激活时，部分组合键会报成 NamedKey::Process：按物理键兜底，避免白板 Ctrl 快捷键失效。
                    Key::Named(NamedKey::Process) | Key::Unidentified(_) => match event.physical_key {
                        PhysicalKey::Code(KeyCode::KeyI) if !l.ctrl => "i",
                        PhysicalKey::Code(KeyCode::KeyP) if !l.ctrl => "p",
                        PhysicalKey::Code(KeyCode::KeyC) => "c",
                        PhysicalKey::Code(KeyCode::KeyV) => "v",
                        PhysicalKey::Code(KeyCode::KeyZ) => "z",
                        PhysicalKey::Code(KeyCode::KeyY) => "y",
                        PhysicalKey::Code(KeyCode::KeyF) => "f",
                        PhysicalKey::Code(KeyCode::KeyK) => "k",
                        PhysicalKey::Code(KeyCode::KeyL) => "l",
                        _ => return false,
                    },
                    _ => return false,
                };
                ch_owned = c.to_ascii_lowercase();
                if let Some(r) = undo_key(&ch_owned, l.ctrl, l.shift) {
                    self.undo(cx.snap, cx.out, r);
                    return true;
                }
                match (ch_owned.as_str(), l.ctrl, l.shift) {
                    _ if zen => return false,
                    ("f" | "k", true, _) => self.search.show(self.overlays.recall.open),
                    ("l", true, _) => self.arrange(cx),
                    ("c", true, false) => self.copy_selected(cx),
                    ("v", true, _) => self.paste_board(cx),
                    ("f", false, _) => self.toggle_focus(cx),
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
                if let Some(prev) = self.right_press {
                    if !self.right_panned && (p[0] - prev[0]).hypot(p[1] - prev[1]) > theme.edit.slop * l.stage.view.dpr {
                        self.right_panned = true;
                        self.menu.close();
                    }
                    if self.right_panned {
                        l.stage.camera.cancel();
                        l.stage.view.pan = [l.stage.view.pan[0] + p[0] - prev[0], l.stage.view.pan[1] + p[1] - prev[1]];
                        self.right_press = Some(p);
                    }
                }
                l.cursor = Some(p);
                self.hold_moved(p, theme, l.stage.view.dpr as f32);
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
                if let Some(d) = self.gesture.moved(p, crate::interact::Mods { shift: l.shift, alt: l.alt }, &l.stage.board) {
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
                    TouchPhase::Started => self.press_left(cx, false),
                    TouchPhase::Moved => self.sketch.moved(p, self.pressure, &l.stage.view, &l.stage.board, theme),
                    _ => self.release_left(cx),
                }
            }
            WindowEvent::MouseInput { state, button, .. } => {
                // 左右键按下先定归属（edit_press.rs）：按在正开着的就地编辑里归它，别处先结束编辑；落在 kb-ui 的层、别的 egui 输入框上的不给白板。
                let over = consumed || on_ui || l.egui.ctx().is_pointer_over_egui();
                match (button, state) {
                    (MouseButton::Left, ElementState::Pressed) if self.space_pan && !over => self.pan = l.cursor,
                    (MouseButton::Left, ElementState::Released) if self.space_pan && self.pan.is_some() => self.pan = None,
                    (MouseButton::Left, ElementState::Pressed) => self.press_left(cx, over),
                    (MouseButton::Left, ElementState::Released) => self.release_left(cx),
                    // 右键：拖动平移画布，未拖动松手时在指针处出菜单（只放操作）；从浮窗/聊天栏按住拖到白板松手不误弹菜单。
                    (MouseButton::Right, ElementState::Pressed) => {
                        if !over && !self.board_covered() && !self.play_view.active() && !self.in_editor(l) {
                            self.right_press = l.cursor;
                            self.right_panned = false;
                        }
                    }
                    (MouseButton::Right, ElementState::Released) => {
                        let was_press = self.right_press.take().is_some();
                        let panned = std::mem::take(&mut self.right_panned);
                        if !panned && was_press && self.claim(cx, over) == crate::edit_press::Owner::Canvas {
                            self.context_menu(cx);
                        }
                    }
                    // 中键拖也平移（不穿透盖层、浮窗、聊天栏）。
                    (MouseButton::Middle, ElementState::Pressed) => {
                        if !over && !self.board_covered() && !self.play_view.active() {
                            self.pan = l.cursor;
                        }
                    }
                    (MouseButton::Middle, ElementState::Released) => self.pan = None,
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
                    MouseScrollDelta::PixelDelta(p) => p.y / theme.view.wheel_px,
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
            WindowEvent::MouseWheel { delta: MouseScrollDelta::PixelDelta(p), .. } if (!consumed || self.in_editor(l)) && !on_ui => {
                l.stage.camera.cancel();
                l.stage.view.pan = [l.stage.view.pan[0] + p.x, l.stage.view.pan[1] + p.y];
            }
            WindowEvent::MouseWheel { delta: MouseScrollDelta::LineDelta(_, y), .. } if (!consumed || self.in_editor(l)) && !on_ui => {
                let (at, factor) = (l.cursor, (f64::from(*y) * theme.view.wheel).exp());
                self.zoom_about(cx, at, factor);
            }
            WindowEvent::PinchGesture { delta, .. } if !consumed && !on_ui => {
                let v = &theme.view;
                let at = l.cursor.unwrap_or([l.stage.view.size[0] / 2.0, l.stage.view.size[1] / 2.0]);
                l.stage.camera.cancel();
                l.stage.view.zoom_at(at, (1.0 + delta).max(v.pinch_min), [v.zoom_min, v.zoom_max]);
            }
            // 聚焦看 / 编辑页走 page_keys.rs 直接读 egui 原始事件，egui 的 consumed 为 false，键盘和输入法必须立刻重画，否则打字要等光标闪烁定时器才上屏。
            WindowEvent::KeyboardInput { .. } | WindowEvent::Ime(_) => {}
            _ => return consumed,
        }
        true
    }

    /// 卡内编辑进行中（kb-ui 的键盘让给打字）。白板快捷键不看它，只看 egui 有没有输入框持焦：框画不出来时编辑还开着，快捷键照常（N 建卡会先结束它）。
    pub(crate) fn card_editing(&self) -> bool {
        matches!(self.editing, Some(crate::edit::Editing::Card(_)))
    }

    fn cancel_drag(&mut self, nav: &mut crate::page::Nav) -> bool {
        use crate::{cross_drop::Source, overlays::Overlay, page::{Opens, BOARD}};
        self.drop_hover = None;
        if self.gesture.busy() {
            self.gesture.cancel();
            self.tap = None;
            return true;
        }
        // 停留才借用另一页。放下前取消，连同临时切换一起退回。
        let from = if self.tray.from_inbox() {
            self.tray.cancel_drag();
            Some(Source::Inbox)
        } else {
            self.overlays.plan.cancel_transfer().inspect(|_| self.overlays.plan.close())
        };
        if let Some(source) = from {
            if source == Source::Inbox {
                self.overlays.inbox.show();
                nav.mark(Opens::Inbox);
            } else {
                if source == Source::Tray { self.tray.open = true; }
                nav.mark(Opens::Page(BOARD));
            }
            return true;
        }
        if self.tray.cancel_drag() || self.overlays.list.cancel_drag() || self.overlays.read.cancel_carry() || self.overlays.recall.cancel_drag() {
            return true;
        }
        if self.overlays.inbox.carrying() { return self.overlays.inbox.back(); }
        self.overlays.plan.cancel_drag()
    }

    /// 窗口失焦：所有"按住"态一处清掉（平移、手势、墨迹、音频擦洗），否则松手事件丢了就卡在按住里。
    fn release_held(&mut self, nav: &mut crate::page::Nav) {
        self.cancel_drag(nav);
        if let Some(crate::edit::Editing::Card(e)) = self.editing.as_mut() {
            e.held = None;
        }
        self.space_pan = false;
        self.pan = None;
        self.right_press = None;
        self.right_panned = false;
        self.gesture.cancel();
        self.sketch.live = None;
        self.float_windows.release_held();
        self.scrub = None;
    }

    pub(crate) fn select_tool(&mut self) {
        self.sketch.tool = kb_scene::ui::InkTool::Select;
        self.sketch.keep = None;
        self.sketch.live = None;
        self.portal_target = None;
        self.toolbar.dismiss();
    }

    fn arrow(&mut self, cx: &mut Cx, dir: [f64; 2]) -> bool {
        let area = self.board_area(cx);
        let Some(l) = cx.live.as_deref_mut() else { return false };
        if self.gesture.sel.is_empty() {
            let stage = &mut l.stage;
            stage.camera.cancel();
            let step = cx.theme.edit.key_pan * stage.view.dpr;
            for (offset, direction) in stage.view.pan.iter_mut().zip(dir) {
                *offset -= direction * step;
            }
            return true;
        }
        let Some(id) = self.gesture.sel.single() else { return false };
        let stage = &mut l.stage;
        let Some(c) = stage.board.drawn() else { return false };
        let Some(&k) = c.spaces.at.get(&id) else { return false };
        let item = &c.spaces.items[k];
        let space = &c.spaces.spaces[item.space];
        let src = &c.snap.instances[item.inst];
        let mut linked = std::collections::HashSet::new();
        for line in &space.lines {
            if !c.snap.relations[line.rel].live() { continue; }
            if line.a == k { linked.insert(line.b); }
            if line.b == k { linked.insert(line.a); }
        }
        let next = space.children.iter().copied().filter_map(|j| {
            let other = &c.spaces.items[j];
            let dst = &c.snap.instances[other.inst];
            if j == k || other.frame.is_some() || src.region != dst.region { return None; }
            let (dx, dy) = (dst.pos[0] - src.pos[0], dst.pos[1] - src.pos[1]);
            direction_rank(dir, dx, dy, linked.contains(&j)).map(|score| (score, j, dst.id))
        }).min_by(|a, b| a.0.0.cmp(&b.0.0).then_with(|| a.0.1.total_cmp(&b.0.1)).then(a.2.cmp(&b.2)));
        let Some((_, j, dst)) = next else { return false };
        self.gesture.sel.set([dst]);
        let (center, _) = crate::camera::placed(c, j, stage.camera.here());
        stage.camera.fly_to(&stage.view, center, stage.view.zoom, area, l.start.elapsed().as_secs_f64(), cx.theme);
        true
    }

    /// 点右上缩放百分比：以白板可见区域的中心缩回 100%（走同一条平滑缩放）。
    pub(crate) fn reset_zoom(&mut self, cx: &mut Cx) {
        let Some(l) = cx.live.as_deref() else { return };
        let back = 1.0 / l.stage.view.zoom;
        self.zoom_about(cx, None, back);
    }

    /// 键盘 - / +：以白板可见区域的中心缩放一下（`[view] key`）。
    fn zoom_key(&mut self, cx: &mut Cx, dir: f64) {
        self.zoom_about(cx, None, (dir * cx.theme.view.key).exp());
    }

    /// 缩放的唯一入口（滚轮、键盘、点百分比）：绕 `at` 缩，没有指针就绕白板可见区域（不含聊天栏、导航条）的中心；上下限和平滑弹簧同一份。
    fn zoom_about(&mut self, cx: &mut Cx, at: Option<[f64; 2]>, factor: f64) {
        let a = self.board_area(cx);
        let Some(l) = cx.live.as_deref_mut() else { return };
        let v = &cx.theme.view;
        let at = at.unwrap_or([(a[0] + a[2]) / 2.0, (a[1] + a[3]) / 2.0]);
        l.stage.camera.zoom_by(&mut l.stage.view, at, factor, [v.zoom_min, v.zoom_max], cx.theme.spring("zoom"));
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

// 正常按键按键盘布局识别。中文输入法接管字母时从扫描码还原。
fn tool_key(key: &Key, physical: PhysicalKey, busy: bool, modified: bool, repeat: bool) -> Option<KeyCode> {
    if busy || modified || repeat { return None; }
    match key {
        Key::Character(c) => match c.to_ascii_lowercase().as_str() {
            "t" => Some(KeyCode::KeyT),
            "n" => Some(KeyCode::KeyN),
            "b" => Some(KeyCode::KeyB),
            "v" => Some(KeyCode::KeyV),
            _ => None,
        },
        Key::Named(NamedKey::Process) | Key::Unidentified(_) => match physical {
            PhysicalKey::Code(code @ (KeyCode::KeyT | KeyCode::KeyN | KeyCode::KeyB | KeyCode::KeyV)) => Some(code),
            _ => None,
        },
        _ => None,
    }
}

#[test]
fn tool_keys_accept_ime_but_ignore_typing_modifiers_and_repeat() {
    for (letter, code) in [("T", KeyCode::KeyT), ("n", KeyCode::KeyN), ("b", KeyCode::KeyB), ("v", KeyCode::KeyV)] {
        for key in [Key::Character(letter.into()), Key::Named(NamedKey::Process)] {
            let press = |busy, modified, repeat| tool_key(&key, PhysicalKey::Code(code), busy, modified, repeat);
            assert_eq!(press(false, false, false), Some(code));
            assert_eq!(press(true, false, false), None);
            assert_eq!(press(false, true, false), None);
            assert_eq!(press(false, false, true), None);
        }
    }
    assert_eq!(tool_key(&Key::Character("文".into()), PhysicalKey::Code(KeyCode::KeyT), false, false, false), None);
}

// 只在按键指向的扇区内选，连线双向可走。同优先级偏向对齐的近邻。
fn direction_rank(dir: [f64; 2], dx: f64, dy: f64, linked: bool) -> Option<(bool, f64)> {
    let forward = dx * dir[0] + dy * dir[1];
    let cross = (dx * dir[1] - dy * dir[0]).abs();
    (forward > 0.0 && cross <= forward).then_some((!linked, forward + cross * 2.0))
}

#[test]
fn arrows_prefer_links_in_the_requested_direction() {
    let right = arrow_direction(&Key::Named(NamedKey::ArrowRight)).unwrap();
    assert!(direction_rank(right, 90.0, 15.0, true).unwrap() < direction_rank(right, 50.0, 0.0, false).unwrap());
    assert!(direction_rank(right, -10.0, 0.0, true).is_none());
    assert!(direction_rank(right, 1.0, 50.0, true).is_none());
    assert!(direction_rank([0.0, -1.0], 0.0, -25.0, false).is_some());
}

fn arrow_direction(key: &Key) -> Option<[f64; 2]> {
    match key {
        Key::Named(NamedKey::ArrowLeft) => Some([-1.0, 0.0]),
        Key::Named(NamedKey::ArrowRight) => Some([1.0, 0.0]),
        Key::Named(NamedKey::ArrowUp) => Some([0.0, -1.0]),
        Key::Named(NamedKey::ArrowDown) => Some([0.0, 1.0]),
        _ => None,
    }
}

fn is_space(k: &Key) -> bool {
    matches!(k, Key::Named(NamedKey::Space)) || matches!(k, Key::Character(c) if c == " ")
}

#[cfg(test)]
#[test]
fn cancelling_a_dwell_returns_to_the_origin_without_writing() {
    use kb_domain::Id;
    use crate::{books, cross_drop::Source, overlays::Overlay, page::{Nav, Opens, BOARD}};
    let mut page = BoardPage::new(crate::read_page::ReadPage::new(books::Books::start(books::start_reader()).reading(|| {})));
    let mut nav = Nav::new();
    page.tray.carry_external(vec![Id(1)], [0.0; 2]);
    assert!(page.cancel_drag(&mut nav));
    assert!(page.overlays.inbox.is_open() && !page.tray.dragging_cards());
    assert!(matches!(nav.rows[nav.current].opens, Opens::Inbox));
    page.overlays.inbox.close();
    for source in [Source::Board, Source::Tray, Source::Inbox] {
        nav.mark(Opens::Plan);
        page.overlays.plan.show();
        page.overlays.plan.carry_external(vec![Id(2)], source);
        assert!(page.cancel_drag(&mut nav));
        assert!(!page.overlays.plan.is_open() && page.overlays.plan.take().is_empty());
        assert_eq!(page.tray.open, source == Source::Tray);
        assert_eq!(page.overlays.inbox.is_open(), source == Source::Inbox);
        let expected = if source == Source::Inbox { Opens::Inbox } else { Opens::Page(BOARD) };
        assert!(nav.rows[nav.current].opens == expected);
        page.tray.close();
        page.overlays.inbox.close();
    }
}
