//! 白板一帧的收尾：kb-ui 和输入框都跑完之后，把这一帧收集到的东西落成动作（见 `BoardPage::finish`）。

use std::time::{Duration, Instant};

use kb_domain::Id;

use crate::{
    board_picker::Choice,
    egui_layer::EguiFrame,
    float_window,
    ops::Request,
    overlays::Effect,
    page::Cx,
    page_keys::End,
    board_page::BoardPage,
};

/// 这一帧画和收事件时攒下的：`finish` 要用的全部。
pub(crate) struct After {
    pub out: kb_ui::Output,
    pub frame: kb_scene::board::Frame,
    pub egui: EguiFrame,
    pub again: Option<Duration>,
    /// (正在打字, 编辑页要的撤销 / 重做)。
    pub typed: (bool, Option<End>),
    pub done: bool,
    pub send_key: bool,
    pub float_act: Option<float_window::Action>,
    pub read_side_pick: Option<Choice>,
    pub ai_click: Option<crate::ai_board_view::Act>,
    pub room_click: Option<Id>,
    pub hop: Option<Duration>,
    pub ai_moving: bool,
    /// 页、聚焦看、播放、盖层页、托盘、浮条、浮窗里有任何一个还在动。
    pub busy: bool,
    pub now: f64,
}

impl BoardPage {
    /// 一帧的收尾：交出编辑页的写回、撤销重做、算下次醒来的时刻、画上屏，再把各处点击落成动作（浮窗切换、盖层页的事、聚焦、AI、让开、意图分发）。
    pub(crate) fn finish(&mut self, cx: &mut Cx, a: After) {
        let After { mut out, frame, egui, again, typed, done, send_key, float_act, read_side_pick, ai_click, room_click, hop, ai_moving, busy, now } = a;
        // 正编辑的卡上按住够久了：交给拖动（edit_press.rs）。
        self.hand_over(cx);
        let (theme, snap) = (cx.theme, cx.snap);
        let Some(l) = cx.live.as_deref_mut() else { return };
        let effects: Vec<Effect> = self.overlays.all().into_iter().flat_map(|o| o.take()).collect();
        let tool = self.tool_intents(cx.out, &out.events, theme, snap.rev);
        let mut list = frame.list;
        list.items.append(&mut out.list.items);
        let presented = l.surface.present(&list, egui);
        let image_drop=self.float_windows.image_drop();
        // 卡片浮窗的写回先发，撤销 / 重做跟在后面（撤的是刚写回的那次）。
        for r in self.float_windows.take_requests() {
            cx.out.send(r);
        }
        if let Some((p,src))=image_drop && let Some(name)=src.strip_prefix("files/") && !self.covers() && !self.play_view.active() {
            let here=l.stage.camera.here();
            cx.out.send(Request::Create{pos:l.stage.view.to_world(p.map(f64::from)),here,into:here,kind:Some(kb_domain::media::Media::Image.kind()),style:None,title:None,body:Some(kb_domain::media::line(name,"")),from:None,enter_edit:false});
        }
        let media_opens = self.float_windows.take_media();
        let audio_seeks = self.float_windows.take_seeks();
        match typed.1 {
            Some(End::Undo) => self.undo(cx.snap, cx.out, Request::Undo),
            Some(End::Redo) => self.undo(cx.snap, cx.out, Request::Redo),
            _ => {}
        }
        // 全局状态条上的撤销图标：等于 Ctrl+Z。
        if cx.nav.notice.undo_clicked(&out.events) {
            self.undo(cx.snap, cx.out, Request::Undo);
        }
        let save = self.float_windows.wake(theme, now);
        let hover_wake = frame.hover_wait.map(Duration::from_secs_f64);
        let retry = l.retry(presented);
        let notice = cx.nav.notice.wake(theme);
        let hold = self.hold_wake(theme);
        l.next_repaint = [again, hop, save, hover_wake, retry, notice, hold].into_iter().flatten().min().map(|d| Instant::now() + d);
        if let Some(action) = cx.nav.notice.take_action(&out.events) {
            match action {
                crate::notice::Action::View(what) => self.apply(cx, Effect::Peek(what)),
                crate::notice::Action::Undo(op) => self.undo(cx.snap, cx.out, Request::UndoSaved(op)),
            }
            if let Some(l) = cx.live.as_deref() { l.window.request_redraw(); }
        }
        for (src, m) in media_opens {
            self.play_path(cx, &src, m);
        }
        for (src, frac) in audio_seeks {
            if let Some(root) = cx.live.as_deref().and_then(|l| l.surface.root.as_deref())
                && let Some(shape) = self.probe.shapes().get(&src)
            {
                self.player.seek_file(root, &src, frac, shape.secs);
            }
        }
        let float_acted = float_act.is_some();
        if let Some(act) = float_act {
            match act {
                crate::float_window::Action::Switch(choice) => {
                    // 演示窗里换板：同星芒片选板，钉住这块当目标，窗里也换成它。
                    cx.chat.pinned = crate::chat::target::pin(&choice);
                    let board = match cx.chat.target() {
                        kb_ai::Target::Board(id) => Some(id),
                        kb_ai::Target::Main => kb_command::main_board(cx.snap, cx.cmd).map(|s| s.region()),
                        kb_ai::Target::NewDemo => None,
                    };
                    self.float_windows.open_demo(board);
                }
                crate::float_window::Action::KeepDemo(board) => {
                    cx.out.send(Request::KeepDemo { board, centre: crate::focus::home(cx.snap) });
                }
                crate::float_window::Action::Jump(node) => cx.open = Some(crate::page::Opens::Jump(node)),
                crate::float_window::Action::Connect(from) => self.search.show_connect(from),
                crate::float_window::Action::Chat(session) => {
                    self.play_view.close();
                    if cx.chat.sessions.iter().any(|s| s.id == session) {
                        cx.chat.unfold();
                        if cx.chat.session.as_ref().is_some_and(|s| s.id == session) {
                            cx.chat.history = false;
                        } else {
                            cx.out.send(cx.chat.open_session(session));
                        }
                    } else {
                        cx.nav.notice.show("原对话已不在", false);
                    }
                }
            }
        }
        if let Some(choice) = read_side_pick {
            self.switch_read_board(cx, choice);
        }
        for e in effects {
            self.apply(cx, e);
        }
        // 退出阅读页或退回书架时收起临时打开的读书白板单张；阅读页要白板对到哪张卡（刚摘上去的、原文标点到的）就对过去。
        if self.overlays.read.take_close_sheet()
            && cx.live.as_deref().and_then(|l| l.stage.camera.here()).is_some_and(|h| {
                cx.snap.instance(h).is_some_and(|i| kb_domain::shelf::holds(i) && !kb_domain::board::is_map(cx.snap, i))
            })
        {
            self.close_sheet(cx);
        }
        let drawn = cx.live.as_ref().and_then(|l| l.stage.board.drawn()).map(|c| c.snap.clone());
        let read = &mut self.overlays.read;
        if let Some(node) = read.board.take().or_else(|| drawn.and_then(|s| read.take_placed(&s))) {
            self.show_beside(cx, node);
        }
        let Some(l) = cx.live.as_deref_mut() else { return };
        if frame.animating || ai_moving || busy || float_acted || self.goto.is_some() || typed.0 || l.stage.camera.flying() || out.animating || again.is_some_and(|d| d.is_zero()) {
            l.window.request_redraw();
        }
        // 编辑这一趟说结束了（Esc、写完，或卡已不在白板画的快照里：edit.rs `gone`）。
        if done {
            self.finish_edit(cx);
        }
        if let Some(act) = ai_click {
            self.ai_act(cx, act);
        }
        if let Some(frame) = room_click {
            cx.out.send(Request::act("make_room", serde_json::json!({ "frame": frame })));
        }
        self.intents(cx, &out, send_key, tool);
        if out.escape {
            self.escape(cx);
        }
    }
}
