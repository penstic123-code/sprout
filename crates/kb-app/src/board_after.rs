//! 白板一帧的收尾：kb-ui 和输入框都跑完之后，把这一帧收集到的东西落成动作（见 `BoardPage::finish`）。

use std::time::{Duration, Instant};

use kb_domain::Id;

use crate::{
    board_picker::Choice,
    edit::Editing,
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
    pub focus_acted: bool,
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
        let After { mut out, frame, egui, again, typed, done, send_key, focus_acted, float_act, read_side_pick, ai_click, room_click, hop, ai_moving, busy, now } = a;
        let (theme, snap) = (cx.theme, cx.snap);
        let Some(l) = cx.live.as_deref_mut() else { return };
        let effects: Vec<Effect> = self.overlays.all().into_iter().flat_map(|o| o.take()).collect();
        let tool = self.tool_intents(cx.out, &out.events, theme, snap.rev);
        let mut list = frame.list;
        list.items.append(&mut out.list.items);
        let presented = l.surface.present(&list, egui);
        // 编辑页的写回先发，撤销 / 重做跟在后面（撤的是刚写回的那次）。
        for r in self.page.take_requests().into_iter().chain(self.focus.take_requests()) {
            cx.out.send(r);
        }
        let media_opens: Vec<_> = self.page.take_media().into_iter().chain(self.focus.take_media()).collect();
        let audio_seeks: Vec<_> = self.page.take_seeks().into_iter().chain(self.focus.take_seeks()).collect();
        match typed.1 {
            Some(End::Undo) => self.undo(cx.snap, cx.out, Request::Undo),
            Some(End::Redo) => self.undo(cx.snap, cx.out, Request::Redo),
            _ => {}
        }
        // 全局状态条上的撤销图标：等于 Ctrl+Z。
        if cx.nav.notice.undo_clicked(&out.events) {
            self.undo(cx.snap, cx.out, Request::Undo);
        }
        let save = self.page.wake(theme, now).into_iter().chain(self.focus.wake(theme, now)).min();
        let hover_wake = frame.hover_wait.map(Duration::from_secs_f64);
        let retry = (!presented).then_some(Duration::from_millis(16));
        let notice = cx.nav.notice.wake(theme);
        l.next_repaint = [again, hop, save, hover_wake, retry, notice].into_iter().flatten().min().map(|d| Instant::now() + d);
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
        if let Some(act) = float_act {
            match act {
                crate::float_window::Action::Switch { mode, choice } => match mode {
                    crate::board_picker::Mode::Demo => {
                        let next = match choice {
                            crate::board_picker::Choice::NewDemo => kb_ai::Target::NewDemo,
                            crate::board_picker::Choice::Main => kb_ai::Target::Main,
                            crate::board_picker::Choice::Board { id, .. } => kb_ai::Target::Board(id),
                            crate::board_picker::Choice::Book => kb_ai::Target::Session,
                        };
                        cx.chat.target = next;
                        self.open_target(cx, next);
                    }
                    crate::board_picker::Mode::Read => {
                        self.switch_read_board(cx, choice);
                    }
                    // 浮动小窗的切换器只有上面两种。
                    crate::board_picker::Mode::Move => {}
                },
                crate::float_window::Action::KeepDemo(board) => {
                    cx.out.send(Request::KeepDemo { board, centre: crate::focus::home(cx.snap) });
                }
            }
        }
        if let Some(choice) = read_side_pick {
            self.switch_read_board(cx, choice);
        }
        for e in effects {
            self.apply(cx, e);
        }
        // 阅读页要白板对到哪张卡（读书白板的第一张、刚摘上去的那张）就对过去。
        let drawn = cx.live.as_ref().and_then(|l| l.stage.board.drawn()).map(|c| c.snap.clone());
        let read = &mut self.overlays.read;
        if let Some(node) = read.board.take().or_else(|| drawn.and_then(|s| read.take_placed(&s))) {
            self.show_beside(cx, node);
        }
        let Some(l) = cx.live.as_deref_mut() else { return };
        if frame.animating || ai_moving || busy || focus_acted || self.goto.is_some() || typed.0 || l.stage.camera.flying() || out.animating || self.spot.busy() || again.is_some_and(|d| d.is_zero()) {
            l.window.request_redraw();
        }
        // 编辑的卡不在当前空间里了（关掉了它所在的单独的板、开了别的）：输入框没处放，保存并结束。
        let here = l.stage.camera.here();
        let left = matches!(&self.editing, Some(Editing::Card(e)) if here.is_some_and(|h| !kb_layout::space::ancestors(snap, e.inst).skip(1).any(|i| i.id == h)));
        if done || left {
            self.finish_edit(cx);
        }
        if let Some(act) = ai_click {
            self.ai_act(cx, act);
        }
        if let Some(frame) = room_click {
            cx.out.send(Request::Act("make_room", serde_json::json!({ "frame": frame })));
        }
        self.intents(cx, &out, send_key, tool);
        if out.escape {
            self.escape(cx);
        }
    }
}
