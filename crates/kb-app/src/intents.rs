//! 白板页面各层画完后的意图分发（含托盘落卡、选白板弹层的结果）：浮条、右键菜单、底部工具条、建议线按钮、提议按钮、位置栏、搜索浮层、右上角工具条（聚焦、树状图）、聊天栏。
//! 一帧只有一个 kb-ui `Ui`，事件都在同一份 `Output` 里；每层只认自己 id 的事件、报"点了什么"（各自的 handle），
//! 这里把它变成命令、镜头动作或页面状态的改动。

use kb_theme::Theme;
use kb_ui::{Event, Output};

use crate::{
    board_bar,
    board_page::BoardPage,
    chat::Intent,
    edge_bar, float_bar, toolbar,
    nav::region_here,
    ops::Request,
    page::{Cx, Outbox},
    search_overlay,
};

/// 把传送门的一项（look 或 cover）改到这些门上：一个门直接发，几个门打成一批（一次撤销）。
fn update_portals(out: &mut Outbox, ids: Vec<kb_domain::Id>, field: &str, value: serde_json::Value) {
    let steps: Vec<_> = ids.into_iter().map(|id| serde_json::json!({ "name": "update_portal", "args": { "component": id, field: value } })).collect();
    if steps.len() == 1 {
        out.send(Request::act("update_portal", steps[0]["args"].clone()));
    } else if !steps.is_empty() {
        out.send(Request::act("batch", serde_json::json!({ "commands": steps })));
    }
}

impl BoardPage {
    /// 白板上 AI 演示那排钮（ai_board_view.rs）：保留 / 拿掉演示板、接着跟随、「AI 改了 N 张」的保留 / 撤回。
    pub(crate) fn ai_act(&mut self, cx: &mut Cx, act: crate::ai_board_view::Act) {
        use crate::ai_board_view::Act;
        match act {
            // 近点：板里的卡在主白板上都没有时，用主白板的落脚点（演示板开着时镜头在板里，不是主白板的坐标）。
            Act::Keep(board) => _ = cx.out.send(Request::KeepDemo { board, centre: crate::focus::home(cx.snap) }),
            Act::Remove(board) => _ = cx.out.send(Request::RemoveDemo(board)),
            Act::Follow => self.ai.resume(),
            Act::Accept => cx.chat.changed = None,
            Act::Revert => {
                if let Some(c) = cx.chat.changed.take() {
                    cx.out.send(Request::Revert(c.ops));
                }
            }
        }
    }

    /// 工具层刚画完、egui 还没画时：调色盘点了一块（选中的卡和框一起改，一次动作），底部工具条换了工具、调了画笔。
    /// 工具条上要整个 Cx 的事（建文字、卡片、框，选图片，托盘，撤销）原样返回，留到 `intents` 里做。
    pub fn tool_intents(&mut self, out: &mut Outbox, events: &[Event], theme: &Theme, rev: u64) -> Option<toolbar::Act> {
        // 浮条：选项写进样式（一次命令）；操作（连线、删除……）留到 intents 里做（要整个 Cx）。
        for it in self.float.handle(events, theme, rev) {
            match it {
                float_bar::Out::Edit(edit) => _ = out.send(Request::Restyle { ids: self.float.target_set().clone(), edit }),
                float_bar::Out::Act(act) => self.todo.push((act, self.float.targets(), self.float.single())),
                float_bar::Out::PickCover => {
                    self.cover_pick.1 = self.float.targets();
                    self.cover_pick.0.start(|d| d.add_filter("图片", kb_domain::media::IMAGES).pick_file());
                }
                float_bar::Out::PortalLook(look) => update_portals(out, self.float.targets(), "look", look.into()),
                float_bar::Out::PortalClearCover => update_portals(out, self.float.targets(), "cover", "".into()),
            }
        }
        if let Some(it) = self.menu.handle(events) {
            self.todo.push(it);
        }
        match self.toolbar.handle(events, theme, &self.sketch)? {
            toolbar::Intent::Pen(pick) => {
                for (path, value) in self.sketch.pick(pick, theme) {
                    out.send(Request::Pen(path, value));
                }
                None
            }
            toolbar::Intent::Board(act) => Some(act),
            toolbar::Intent::Layout(keys) => {
                out.send(Request::SetLook(&["toolbar", "bar"], toml::Value::Array(keys.into_iter().map(toml::Value::String).collect())));
                None
            }
            toolbar::Intent::Keep(tool) => {
                self.sketch.tool = tool;
                self.sketch.keep = Some(tool);
                None
            }
        }
    }

    /// 工具条上点的托盘 / 撤销等（文字、卡片、白板是工具，在白板上点一下才建，canvas.rs `release`）：表格直接建在视野正中，附件开选文件框（选完在 `intents` 开头放到当前白板），收集盒同快捷键 I。
    fn tool(&mut self, cx: &mut Cx, it: toolbar::Act) {
        match it {
            toolbar::Act::Portal => {
                if self.sketch.tool == kb_scene::ui::InkTool::Portal {
                    self.sketch.tool = kb_scene::ui::InkTool::Select;
                    self.portal_target = None;
                } else {
                    self.portal_picker.toggle();
                }
            }
            toolbar::Act::Tray => self.tray.toggle(),
            toolbar::Act::Attach => self.files.open(),
            toolbar::Act::Undo => self.undo(cx.snap, cx.out, Request::Undo),
        }
    }

    /// 这一帧画完后：建议线、提议、位置栏、新建卡、工具条、搜索、要预览的历史版本、聊天栏。
    pub fn intents(&mut self, cx: &mut Cx, out: &Output, send_key: bool, tool: Option<toolbar::Act>) {
        if let Some(files) = self.files.take() {
            self.drop_files(cx, files, false);
        }
        if let Some(text) = self.stroke_save.take() {
            cx.nav.notice.show(text, false);
        }
        if crate::stroke_bar::save_clicked(&out.events)
            && let Some(l) = cx.live.as_deref()
        {
            let placed = l.stage.board.placed_strokes(Some(self.gesture.sel.strokes()), &l.stage.view);
            if let Some((list, size)) = kb_scene::ink::export::list(&placed, cx.theme, &l.stage.view) {
                self.stroke_save.start(list, size);
            }
        }
        if let Some(picked) = self.cover_pick.0.take() {
            let ids = std::mem::take(&mut self.cover_pick.1);
            if let Some(file) = picked
                && !ids.is_empty()
            {
                cx.out.send(Request::SetCover { ids: ids.into_iter().collect(), file });
            }
        }
        if let Some(it) = self.edges.handle(&out.events) {
            match it {
                edge_bar::Intent::Confirm(s) => _ = cx.out.send(Request::Restate { from: s.from, to: s.to, ty: s.ty, confirm: true }),
                edge_bar::Intent::Reject(s) => _ = cx.out.send(Request::Restate { from: s.from, to: s.to, ty: s.ty, confirm: false }),
                edge_bar::Intent::Jump(node) => {
                    self.gesture.sel.clear();
                    self.jump(cx, node);
                }
                edge_bar::Intent::Note(key) => {
                    let was = cx.snap.relations.iter().find(|r| key.is(r)).and_then(|r| r.note.clone());
                    self.editing = Some(crate::edit::Editing::Note(crate::note_edit::NoteEdit::new(key, was)));
                }
                edge_bar::Intent::Delete(key) => {
                    self.gesture.sel.clear();
                    cx.out.send(Request::Connect { from: key.from, to: key.to, ty: Some(key.ty), note: None, remove: true });
                }
            }
        }
        if let Some(dest) = cx.live.as_deref().and_then(|l| self.edge_tags.handle(&out.events, &l.stage.board.hits().edge_tags)) {
            if dest.is_frame
                && let Some(frame) = dest.inst
            {
                self.jump_area(cx, frame);
            } else if let Some(inst) = dest.inst {
                self.jump_to_inst(cx, inst);
            } else {
                self.jump(cx, dest.node);
            }
        }
        if let Some((key, accept)) = self.props.handle(&out.events) {
            cx.out.send(Request::resolve(key, accept));
        }
        let here = cx.live.as_deref().and_then(|l| l.stage.camera.here());
        if out.events.iter().any(|e| matches!(e, kb_ui::Event::Clicked(i) if *i == crate::board_status::zoom_id())) {
            self.reset_zoom(cx);
        }
        if let Some(act) = self.crumbs.handle(&out.events, cx.theme, cx.snap, here, &self.map_ord) {
            match act {
                crate::crumbs::Action::SwitchMap(crate::crumbs::MapPick::Main) => self.switch_map(cx, None),
                crate::crumbs::Action::SwitchMap(crate::crumbs::MapPick::Map(id)) => self.switch_map(cx, Some(id)),
                crate::crumbs::Action::SwitchMap(crate::crumbs::MapPick::NewMap) => {
                    let tag = crate::ops::next_tag();
                    self.new_map_tag = Some(tag);
                    cx.out.send(Request::Act("map", serde_json::json!({ "new": true }), tag));
                }
                crate::crumbs::Action::Region(r) => self.fit_region_crumb(cx, r),
                crate::crumbs::Action::Frame(f) => self.fit(cx, f),
                crate::crumbs::Action::Back => _ = self.go_back(cx),
            }
        }
        if let Some(it) = tool {
            self.tool(cx, it);
        }
        for (act, targets, single) in std::mem::take(&mut self.todo) {
            self.act(cx, act, &targets, single);
        }
        // ＋ / Ctrl+Alt+N：建一张不摆上白板的草稿（就在收集盒里），回来时（Reply::Drafted）沉浸打开。
        if std::mem::take(&mut self.new_paper) {
            cx.out.send(Request::Draft);
        }
        search_overlay::handle(&out.events, &mut self.search);
        if let Some(node) = self.search.picked_area.take() {
            self.jump(cx, node);
            self.search.close();
        }
        if let Some(node) = self.search.picked.take() {
            if let Some(from) = self.search.connect_from {
                cx.out.send(Request::Connect { from, to: node, ty: None, note: None, remove: false });
            } else if self.search.flashcards_only {
                if kb_domain::deck::Decks::read(cx.snap).get(node).is_some() {
                    self.overlays.recall.enter(Some(node));
                } else {
                    self.page.open(node, crate::page_view::Origin::Inbox);
                }
            } else {
                self.jump(cx, node);
            }
            self.search.close();
        }
        if let Some(session) = self.search.picked_chat.take() {
            cx.chat.unfold();
            cx.out.send(cx.chat.open_session(session));
            self.search.close();
        }
        for it in self.bar.handle(&out.events) {
            match it {
                board_bar::Intent::Back => {
                    let h = Self::here(cx);
                    self.spot.back(cx.snap, cx.theme, h);
                }
                board_bar::Intent::Depth(n) => {
                    self.spot.depth = n;
                    let h = Self::here(cx);
                    self.spot.refresh(cx.snap, cx.theme, h);
                }
                board_bar::Intent::Filter(n) => {
                    self.spot.filter = n;
                    let h = Self::here(cx);
                    self.spot.refresh(cx.snap, cx.theme, h);
                }
            }
        }
        if let Some(q) = self.search.due() {
            if self.search.flashcards_only {
                self.search.search_flashcards(q, cx.snap, cx.theme);
            } else {
                cx.out.send(Request::Search(q));
            }
        }
        // 新对话的活跃区域只在真发消息时算（扫全部根实例）；聊天栏宽度按点之前的算。
        let (side, snap) = (self.board_area(cx)[0], cx.snap);
        let stage = cx.live.as_deref().map(|l| &l.stage);
        let intents = cx.chat.finish(cx.out, out, send_key, self.ui.link_at(), || stage.and_then(|s| region_here(snap, s, side)));
        let any = !intents.is_empty() || !out.events.is_empty();
        for it in intents {
            match it {
                Intent::Focus(region) => self.focus_region(cx, region),
                Intent::Jump(node) => self.jump(cx, node),
                Intent::Demo(board) => {
                    if kb_domain::demo::is_board(cx.snap, board) {
                        self.float_windows.open_frame(cx.snap, board);
                    } else {
                        self.float_windows.close_demo();
                        _ = self.open_board(cx, board);
                    }
                }
                Intent::OpenTarget(target) => self.open_target(cx, target),
                Intent::Step { board, cards } => self.show_step(cx, board, &cards),
                Intent::Said(text) => cx.nav.notice.show(text, true),
                Intent::Send(_) | Intent::Keep(..) => unreachable!("finish 已经发走"),
            }
        }
        if let (true, Some(l)) = (any, cx.live.as_deref()) {
            l.window.request_redraw();
        }
    }

    /// 选白板的弹层选定一块：不是在搬卡就是给传送门工具定目的地（之后点哪放哪）；搬卡就整批 `gather` 到那块白板。
    pub(crate) fn portal_choice(&mut self, cx: &mut Cx, choice: &crate::board_picker::Choice) {
        use crate::board_picker::{Choice, key_of, space_of};
        let (snap, main) = (cx.snap, &cx.cmd.space.default_board);
        let target = match choice {
            Choice::Main => snap.region_named(main).map(|r| r.id),
            Choice::Board { id, .. } => Some(*id),
            _ => None,
        };
        let Some(to) = target else { return };
        let moving = std::mem::take(&mut self.moving);
        if moving.is_empty() {
            self.portal_target = Some(to);
            self.sketch.tool = kb_scene::ui::InkTool::Portal;
        } else if let Some(space) = space_of(snap, main, key_of(snap, main, choice)) {
            self.gesture.sel.clear();
            if cx.out.send(Request::act("gather", serde_json::json!({ "ids": moving, "bring": Vec::<kb_domain::Id>::new(), "region": space.region(), "parent": space.parent() }))) {
                cx.nav.notice.show("已移走", true);
            }
        }
    }

    /// 收集盒托盘松手的落点：落在哪个框（没有就是当前空间）、换算成那个空间的局部坐标。卡和整块白板共用这一份。
    fn tray_spot(cx: &Cx, at: [f32; 2]) -> Option<(Option<kb_domain::Id>, [f64; 2])> {
        let l = cx.live.as_deref()?;
        let here = l.stage.camera.here();
        let into = Self::landing(&l.stage.board, at, &std::collections::HashSet::new(), here);
        let raw = l.stage.view.to_world([at[0] as f64, at[1] as f64]);
        let pos = if into == here {
            raw
        } else if let Some(c) = l.stage.board.drawn() {
            c.spaces.convert(here, into, raw)
        } else {
            kb_layout::space::Spaces::of(cx.snap, cx.space.geometry).convert(here, into, raw)
        };
        Some((into, pos))
    }

    /// 托盘里拖出来松手的卡和整块白板落到白板上。
    pub(crate) fn tray_drops(&mut self, cx: &mut Cx) {
        let snap = cx.snap;
        // 单张卡：收集盒里的散卡 `place`；收集盒白板里的卡已经有实例，`move` 它本身（不多出一个实例，一步、一次撤销）。
        if let Some((node, from, at)) = self.tray.take_drop()
            && let Some((into, pos)) = Self::tray_spot(cx, at)
        {
            match from {
                Some(inst) => _ = cx.out.send(Request::act("move", kb_command::at_args(snap, &cx.cmd.space, pos, into, &[("instance", serde_json::json!(inst))]))),
                None => _ = cx.out.send(Request::act("place", kb_command::at_args(snap, &cx.cmd.space, pos, into, &[("node", serde_json::json!(node)), ("style", serde_json::json!(null))]))),
            }
        }
        // 收集盒托盘拖出整块白板：摆的是那块白板本身（连同里面的卡、子白板、排版），不另建、不复制；一次操作、一次撤销。
        // 演示板是一个框：保留它并挪到落点；收回的子白板也是一个框（在架子上）：挪回落点；独立的白板是一个区域：nest_board 把它整块搬进来成为子白板。
        if let Some((board, at)) = self.tray.take_drop_board()
            && let Some((into, pos)) = Self::tray_spot(cx, at)
        {
            match board.frame.and_then(|f| snap.instance(f)) {
                Some(frame) if snap.nodes.get(&frame.node).is_some_and(kb_domain::demo::is_demo) => {
                    _ = cx.out.send(Request::act("batch", serde_json::json!({ "commands": crate::demo_steps::keep_at(frame, kb_command::at_args(snap, &cx.cmd.space, pos, into, &[("instance", serde_json::json!(frame.id))])) })))
                }
                Some(frame) => _ = cx.out.send(Request::act("move", kb_command::at_args(snap, &cx.cmd.space, pos, into, &[("instance", serde_json::json!(frame.id))]))),
                None => {
                    let args = kb_command::at_args(snap, &cx.cmd.space, pos, into, &[("board", serde_json::json!(board.region))]);
                    _ = cx.out.send(Request::act("nest_board", args));
                }
            }
        }
    }
}
