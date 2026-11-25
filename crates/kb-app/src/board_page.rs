//! 白板页面：白板专属的状态（手势、编辑、拖动预览、工具条、面包屑、线按钮、提议、调色盘、手绘）和它的 `Page` 实现：
//! 输入路由（鼠标在聊天栏或工具条上就不给白板）、命令线程回复的去处、每帧的画法。
//! 点按和编辑在 canvas.rs，镜头和跳转在 nav.rs，各工具条的意图分发在 intents.rs。
//! 快捷键：F 聚焦选中的卡，Esc 返回上一层聚焦（没在聚焦就飞出一层框），Ctrl+F 搜索，Ctrl+L 整理当前空间的布局，Ctrl+Z / Ctrl+Y 撤销重做。

use std::{
    collections::HashSet,
    path::Path,
    time::Instant,
};

use kb_domain::Id;
use kb_scene::Ui;
use winit::{
    event::{ElementState, MouseButton, MouseScrollDelta, TouchPhase, WindowEvent},
    keyboard::{Key, NamedKey},
};

use crate::{
    board_bar::{self, Bar},
    chat::{ChatPane, links::Links},
    crumbs::Crumbs,
    edge_bar::EdgeBar,
    edit::{self, Editing},
    ink_bar::InkBar,
    interact::Interact,
    layers::{self, Pass, Panels, run_layer, stack},
    note_edit,
    ops::{Reply, Request},
    page::{Cx, Event, Page},
    paint_bar::PaintBar,
    proposal_bar::ProposalBar,
    sketch::Sketcher,
    spotlight::Here,
};

pub struct BoardPage {
    /// 拖动松手后、move 的快照回来前，这些卡按这个偏移画（乐观的临时状态）。
    pub settle: Option<(HashSet<Id>, [f64; 2])>,
    /// 左边的聊天栏（chat/）。AI 每来一个事件就叫醒一次，重画时取走。
    pub pane: ChatPane,
    /// 右上角的工具条：搜索、聚焦、树状图。
    pub bar: Bar,
    /// 顶部的面包屑（进了哪些框）。
    pub crumbs: Crumbs,
    /// 建议关系线上的悬停按钮。
    pub edges: EdgeBar,
    /// 提议按钮（和建议线的按钮同一份 kb-ui 状态，见 edges）。
    pub props: ProposalBar,
    /// 选区下方的调色盘（纸色、皮肤），画在建议线按钮那一份 kb-ui 状态里。
    pub paint: PaintBar,
    /// 整理会话里还没点的提议：命令线程每次改完从库里读回来，白板的虚线框和聊天栏的按钮都读这一份。
    pub proposals: Vec<kb_scene::ui::Proposed>,
    /// 左下角的手绘工具和正在画的一笔。
    pub ink: InkBar,
    pub sketch: Sketcher,
    /// 右键 / 中键拖动平移时上一个鼠标位置。
    pub pan: Option<[f64; 2]>,
    pub gesture: Interact,
    /// 正在编辑的卡或线上的批注。
    pub editing: Option<Editing>,
    /// 触笔的压力 0–1；鼠标没有压力，固定为 1。
    pub pressure: f64,
}

impl BoardPage {
    pub fn new(folder: Option<&Path>, notice: Option<String>) -> Self {
        let mut bar = Bar::default();
        bar.notice = notice.map(|n| (n, Instant::now()));
        BoardPage {
            settle: None,
            pane: ChatPane { links: Links::new(folder), ..ChatPane::default() },
            bar,
            crumbs: Crumbs::default(),
            edges: EdgeBar::default(),
            props: ProposalBar::default(),
            paint: PaintBar::default(),
            proposals: Vec::new(),
            ink: InkBar::default(),
            sketch: Sketcher::default(),
            pan: None,
            gesture: Interact::new(),
            editing: None,
            pressure: 1.0,
        }
    }

    /// 白板的当前空间和 `[space]` 设置：聚焦的临时位置按它的坐标排（spotlight.rs）。
    pub fn here(cx: &Cx) -> Here {
        (cx.live.as_ref().and_then(|l| l.stage.board.space()), cx.space)
    }

    /// 聊天栏此刻盖住的宽度（物理像素）；收起时为 0。
    pub fn side_width(&self, cx: &Cx) -> f64 {
        layers::side_width(cx.theme, self.pane.folded, cx.live.as_ref().map_or(1.0, |l| l.stage.view.dpr))
    }

    /// 白板露出来的那块（聊天栏右边），屏幕物理像素 [x0, y0, x1, y1]：飞相机按它取景。
    pub fn board_area(&self, cx: &Cx) -> [f64; 4] {
        let size = cx.live.as_ref().map_or([0.0; 2], |l| l.stage.view.size);
        [self.side_width(cx), 0.0, size[0], size[1]]
    }

    /// 输入路由：返回要不要再画一帧。
    fn input(&mut self, cx: &mut Cx, event: &WindowEvent, consumed: bool) -> bool {
        let Some(l) = cx.live.as_deref_mut() else { return false };
        // 鼠标在聊天栏或工具条上：按下、滚轮、悬停都不给白板。
        let on_chat = l.cursor.is_some_and(|p| self.pane.over(p) || self.bar.over(p) || self.crumbs.over(p) || self.edges.over(p) || self.ink.over(p));
        let theme = cx.theme;
        match event {
            WindowEvent::KeyboardInput { event, .. } if event.state == ElementState::Pressed && !l.egui.ctx().egui_wants_keyboard_input() => {
                if event.logical_key == Key::Named(NamedKey::Escape) {
                    self.escape(cx);
                    return false;
                }
                let Key::Character(c) = &event.logical_key else { return false };
                match (c.to_ascii_lowercase().as_str(), l.ctrl, l.shift) {
                    ("z", true, false) => _ = cx.out.send(Request::Undo),
                    ("z", true, true) | ("y", true, _) => _ = cx.out.send(Request::Redo),
                    ("f", true, _) => self.bar.search.grab = true,
                    ("l", true, _) => self.arrange(cx),
                    ("f", false, _) => self.toggle_focus(cx),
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
                self.gesture.moved(p, &l.stage.board);
                self.sketch.moved(p, self.pressure, &l.stage.view, &l.stage.board, theme);
            }
            // 触笔：带压力的话记下来；手绘工具开着时按下、移动、抬起当作左键。
            WindowEvent::Touch(t) if self.sketch.active() && !on_chat => {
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
                    (MouseButton::Left, ElementState::Pressed) if !consumed && !over_input && !on_chat => {
                        // 点到输入框外面：先保存当前编辑，再照常处理这一下点击。
                        self.finish_edit(cx);
                        self.press(cx);
                    }
                    (MouseButton::Left, ElementState::Released) => self.release(cx),
                    (MouseButton::Right | MouseButton::Middle, s) => self.pan = if *s == ElementState::Pressed { l.cursor } else { None },
                    _ => return false,
                }
            }
            WindowEvent::MouseWheel { delta, .. } if !consumed && !on_chat => {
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
            Reply::Opened { session, messages, sessions, ai, proposals } => {
                self.pane.opened(session, &messages, sessions, ai);
                self.proposals = proposals;
            }
            // 后台整理主动推来的会话列表：不是哪个请求的回复。
            Reply::Sessions(list, proposals) => {
                self.pane.sessions = list;
                self.proposals = proposals;
            }
            Reply::Proposals(list) => self.proposals = list,
            Reply::Turn { session, turn, canvas } => self.pane.started(session, turn, canvas),
            Reply::Ai(info) => self.pane.ai = info,
            Reply::Found(q, hits) => self.bar.search.found(q, hits),
            Reply::Canvas { region, rev, snap } => self.pane.previews.loaded(region, rev, snap),
            Reply::Component { id, rev, comp } => self.pane.previews.loaded_card(id, rev, comp),
            // 调色盘跳过了手写的、解析不了的覆盖：一句安静的状态告诉用户这几张没改。
            Reply::Restyled { skipped } if skipped > 0 => self.bar.notice = Some((format!("{skipped} 张卡的样式是手写的，没有改"), Instant::now())),
            Reply::Restyled { .. } | Reply::Created(None) | Reply::Done => {}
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
                self.bar.spot.refresh(cx.snap, cx.theme, h);
            }
            Event::Reply(r) => self.reply(cx, r),
        }
        true
    }

    fn wants_board(&self) -> bool {
        true
    }

    fn frame(&mut self, cx: &mut Cx) {
        // AI 一轮进行中：取走已经到的事件；这一轮改白板的操作记成一次动作，排队的话随后发出。
        for r in self.pane.poll() {
            cx.out.send(r);
        }
        let side = self.side_width(cx) as f32;
        let (theme, snap) = (cx.theme, cx.snap);
        let Some(l) = cx.live.as_deref_mut() else { return };
        let now = l.start.elapsed().as_secs_f64();
        let reduced = crate::os_motion::reduced();
        // 收预览；相机飞一步（到了就进框）；工具条按飞完的当前空间取后台结果。
        self.pane.previews.poll();
        self.pane.previews.set_space(cx.space);
        l.stage.begin(self.bar.shown(), now, reduced, theme);
        self.bar.poll(snap, theme, (l.stage.board.space(), cx.space));
        if cx.out.pending == 0 && l.stage.board.rev() >= Some(snap.rev) {
            self.settle = None;
        }
        // 拖动、框选时不算悬停，免得一路掠过的卡片都闪一下；鼠标在聊天栏上时也不算。
        let free = l.cursor.filter(|p| !self.gesture.busy() && !self.pane.over(*p) && !self.bar.over(*p)).map(|p| p.map(|v| v as f32));
        // 鼠标在建议线的按钮上：白板不算悬停（按钮下面可能压着别的卡）。
        let cursor = free.filter(|p| !self.edges.over([p[0] as f64, p[1] as f64]));
        // 拖动预览：祖先也选中的卡跟着框走，不再自己加一次位移（和松手时 ops::lifted 同一份规则）。
        let lifting = self.gesture.drag_offset(&l.stage.view).map(|d| (l.stage.shown().map_or_else(|| self.gesture.selected.clone(), |c| crate::ops::lifted(&c.snap, &self.gesture.selected)), d));
        let ui = Ui {
            cursor,
            selected: &self.gesture.selected,
            drag: match &lifting {
                Some((ids, d)) => Some((ids, *d)),
                None => self.settle.as_ref().map(|(ids, d)| (ids, *d)),
            },
            marquee: self.gesture.marquee(),
            editing: match &self.editing {
                Some(Editing::Card(e)) => Some(e.inst),
                _ => None,
            },
            link: self.gesture.link(),
            bend: self.gesture.bend(&l.stage.view),
            note_edit: match &self.editing {
                Some(Editing::Note(n)) => Some(&n.key),
                _ => None,
            },
            ink: self.sketch.active(),
            focus: self.bar.view(),
            sketch: self.sketch.live.as_ref(),
            proposals: &self.proposals,
        };
        // 白板报的进入 / 退出：换坐标系（下一帧画面不动）；聊天栏、工具条、面包屑各画各的。
        let frame = l.stage.draw(snap, theme, &ui, self.bar.shown(), now);
        let input = l.uin.take();
        let dpr = l.stage.view.dpr as f32;
        let pass = Pass { theme, input: &input, dpr, now, reduced };
        let can_focus = self.gesture.selected.len() == 1;
        let Panels { mut out, fields, mut bar_out, query: query_rect, mut crumb_out, crumb_names } =
            layers::panels(&pass, &mut self.pane, &mut self.bar, &mut self.crumbs, snap, &l.stage.view, l.stage.camera.path(), can_focus, &self.proposals);
        let win = [l.stage.view.size[0] as f32, l.stage.view.size[1] as f32];

        // 左下角的手绘工具：再一份 kb-ui 状态。
        let sketch = &self.sketch;
        let ((), mut ink_out) = run_layer(&pass, &mut self.ink, |o| &mut o.ui, |ink, ui| ink.frame(ui, theme, side, win, dpr, sketch));
        // 建议线上的确认 / 拒绝：又一份 kb-ui 状态，按这一帧画出来的线放。
        // 提议框的确认 / 拒绝、选区下方的调色盘也画在这一份里，不摆在聊天栏、工具条、顶栏、手绘工具上。
        // 调色盘不出的时候：正在编辑卡片（输入框在卡上）、手势进行中（拖动、框选、拖线），树状图和聚焦（只读的临时排布）。
        let none = HashSet::new();
        let paintable = self.editing.is_none() && !self.gesture.busy() && self.bar.view().is_none();
        let picked = if paintable { &self.gesture.selected } else { &none };
        let (board, props, paint, avoid) = (&l.stage.board, &mut self.props, &mut self.paint, [&self.bar.hits[..], &self.crumbs.hits[..], &self.ink.hit[..]]);
        let ((), mut edge_out) = run_layer(&pass, &mut self.edges, |o| &mut o.ui, |edges, ui| {
            edges.frame(ui, theme, board, free, dpr);
            props.frame(ui, theme, board, dpr, side, &avoid, &mut edges.hits);
            paint.frame(ui, theme, board, snap, picked, dpr, side, win, &avoid, &mut edges.hits);
        });
        let new_card = self.tool_intents(cx.out, &edge_out, &ink_out, side, &l.stage.view, theme);
        let grab = std::mem::take(&mut self.bar.search.grab);

        let mut done = false;
        let mut send_key = false;
        let (pane, bar, editing) = (&mut self.pane, &mut self.bar, &mut self.editing);
        let (egui, again) = l.egui.run(&l.window, |ctx| {
            done = match editing.as_mut() {
                Some(Editing::Card(e)) => matches!(edit::show(ctx, e, frame.edit.as_ref(), dpr), edit::Outcome::Done),
                Some(Editing::Note(n)) => matches!(note_edit::show(ctx, n, &l.stage.board, theme, l.stage.view.zoom as f32, dpr), edit::Outcome::Done),
                None => false,
            };
            send_key = pane.fields(ctx, &fields, theme, dpr);
            board_bar::search_field(ctx, &mut bar.search.query, query_rect, theme, dpr, grab);
        });
        let mut list = frame.list;
        for o in [&mut out, &mut bar_out, &mut crumb_out, &mut edge_out, &mut ink_out] {
            stack(&mut list, o);
        }
        l.surface.present(&list, egui);
        l.next_repaint = again.map(|d| Instant::now() + d);
        // 预览、聚焦在后台算着时也继续画，算好那帧换上。
        if frame.animating || l.stage.camera.flying() || crumb_out.animating || self.pane.previews.busy() || self.pane.links.busy() || self.bar.busy() || out.animating || bar_out.animating || edge_out.animating || ink_out.animating || again.is_some_and(|d| d.is_zero()) {
            l.window.request_redraw();
        }
        // 换了空间（进出框）：输入框的位置属于旧空间，保存并结束。
        let left = matches!(&self.editing, Some(Editing::Card(e)) if e.space != l.stage.board.space());
        if done || left {
            self.finish_edit(cx);
        }
        self.intents(cx, &out, send_key, &bar_out, &crumb_out, crumb_names.len(), &edge_out, new_card);
    }
}
