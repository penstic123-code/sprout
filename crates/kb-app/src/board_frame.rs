//! 白板一帧的三步（`BoardPage::frame` 的主体）：画（kb-ui 从下往上摆好）、收结果（各层的事件落成状态改动和写入）、egui（输入框）。
//! 三步共用的值收在 `Shared`，每步自己按需取；盖层页的 `PageIn` 只在 `page_in` 一处拼。

use std::{collections::HashSet, sync::Arc};

use kb_domain::{Id, Snapshot};
use kb_scene::skins::Sounds;
use kb_theme::Theme;

use crate::{
    board_bar::Tools,
    board_page::BoardPage,
    board_scene::{Scene, playing},
    edit::{self, Editing},
    egui_layer::{EguiFrame, Ending},
    float_bar, float_window,
    layers::{self, COVER, FLOAT, INK, LINES, PLAY, Pass},
    name_edit, note_edit,
    ops::Request,
    overlays::PageIn,
    page::{Cx, Opens},
    page_keys::End,
    play_view, search_overlay, sheet_edit, toolbar,
    views::Views,
};

/// 一帧三步共用的值（取一次，各步只读）。
pub(crate) struct Shared<'a> {
    pub theme: &'a Theme,
    pub snap: &'a Arc<Snapshot>,
    pub area: [f32; 4],
    pub side: f32,
    pub win: [f32; 2],
    pub input: kb_ui::Input,
    pub pointer: Option<[f32; 2]>,
    pub dpr: f32,
    pub now: f64,
    pub unix: i64,
    pub reduced: bool,
    /// 知识库文件夹（拷出来，免得整帧都借着窗口）。
    pub root: Option<std::path::PathBuf>,
    pub zen: bool,
    pub covers: bool,
    pub here: Option<Id>,
    pub ai: Arc<crate::chat::AiInfo>,
}

/// 画完后留下的：kb-ui 的输出、输入框的位置、白板是否被盖住、有没有哪一层还在动。
pub(crate) struct Drawn {
    pub fields: crate::chat::Fields,
    pub out: kb_ui::Output,
    pub covered: bool,
    pub busy: bool,
}

/// 收结果时攒下、留给收尾的点击。
pub(crate) struct Taken {
    pub float_act: Option<float_window::Action>,
    pub read_side_pick: Option<crate::board_picker::Choice>,
    pub ai_click: Option<crate::ai_board_view::Act>,
    pub room_click: Option<Id>,
}

/// egui 这一步的结果。
pub(crate) struct Typed {
    pub egui: EguiFrame,
    pub again: Option<std::time::Duration>,
    pub typed: (bool, Option<End>),
    pub done: bool,
    pub send_key: bool,
}

/// 盖层页和浮层这一帧的输入：拼 `PageIn` 只有这一处（要借的几份在 `BoardPage` 里，调用方按字段传，免得和别的可变借用冲突）。
fn page_in<'a>(sh: &'a Shared, views: &'a Views, comps: &'a crate::comps::Comps, import: &'a crate::transfer::Phase, floats: bool, cmd: &'a Arc<kb_command::Settings>, space: kb_scene::space::Config) -> PageIn<'a> {
    PageIn { theme: sh.theme, snap: sh.snap, area: sh.area, win: sh.win, input: &sh.input, pointer: sh.pointer, dpr: sh.dpr, now: sh.now, unix: sh.unix, reduced: sh.reduced, root: sh.root.as_deref(), feeds: views.feeds(), feeds_rev: views.rev(), comps: comps.parsed(), cfg: &cmd.page, settings: cmd, space, today: views.today(), ai: &sh.ai, import, floats }
}

impl BoardPage {
    /// 一帧开头取一次共用的值；窗口没有（没开知识库）就 None。
    pub(crate) fn shared<'a>(&mut self, cx: &mut Cx<'a>, sc: &Scene, zen: bool) -> Option<Shared<'a>> {
        let (theme, snap) = (cx.theme, cx.snap);
        let ai = cx.chat.ai.clone();
        let l = cx.live.as_deref_mut()?;
        self.float_windows.set_focused(l.focused);
        Some(Shared {
            theme,
            snap,
            area: sc.area,
            side: sc.side,
            win: [l.stage.view.size[0] as f32, l.stage.view.size[1] as f32],
            input: l.uin.take(),
            pointer: sc.pointer,
            dpr: l.stage.view.dpr as f32,
            now: sc.now,
            unix: kb_command::clock::now(),
            reduced: sc.reduced,
            root: l.surface.root.clone(),
            zen,
            covers: sc.covers,
            here: sc.here,
            ai,
        })
    }

    /// 第一步，画：这一帧的 kb-ui 从下往上摆好（线上按钮、浮条、手绘工具、位置栏、工具条、托盘、盖层页、聚焦、播放、聊天栏），收回事件和输入框的位置。
    pub(crate) fn draw(&mut self, cx: &mut Cx, sh: &Shared, sc: &mut Scene) -> Option<Drawn> {
        let (theme, snap, area, side, win, pointer, dpr, now, reduced, zen, covers, here) = (sh.theme, sh.snap, sh.area, sh.side, sh.win, sh.pointer, sh.dpr, sh.now, sh.reduced, sh.zen, sh.covers, sh.here);
        let (cx_cmd, cx_space) = (cx.cmd, cx.space);
        let input = &sh.input;
        let root = sh.root.as_deref();
        let (dragging, spot_free, sizing_inst, board_held, board_hover, drop_n) = (sc.dragging, sc.spot_free, sc.sizing_inst, sc.board_held, sc.board_hover, sc.drop_n);
        let mut drag_prims = std::mem::take(&mut sc.drag_prims);
        let l = cx.live.as_deref_mut()?;
        let audio_playing = playing(&sc.track, &self.probe);
        let pass = Pass { theme, input, dpr, now, reduced, win, search: self.search.open.then_some(&self.search), zen, peek: zen && self.nav_peek() };
        // 浮条不出的时候：正在编辑卡片（输入框在卡上）、手势进行中（拖动、框选、拖线），树状图和聚焦（只读的临时排布）。
        let none = HashSet::new();
        let paintable = self.editing.is_none() && !self.gesture.busy() && spot_free;
        let picked = if paintable { self.gesture.sel.cards() } else { &none };
        let picked_edge = paintable.then_some(self.gesture.sel.edge()).flatten();
        let editing_note = matches!(self.editing, Some(Editing::Note(_)));
        // kb-ui 这一帧：从下往上摆。线上的按钮（按这一帧画出来的线放）、提议框的按钮、浮条 → 手绘工具 → 位置栏、工具条、聊天栏；右键菜单盖在它们上面。
        let (board, view) = (&l.stage.board, &l.stage.view);
        self.place = crate::crumbs::located(board.index(), snap, area, here, theme.map.here);
        let tools = Tools { spot: &self.spot };
        // 白板的选中和眼前这块白板告诉聊天栏：输入框上方的小片跟着选中走，星芒片没钉住时目标就是它（位置栏最里面那个框，不在框里是当前地图框或露出来那块中心的区域，同 nav.rs `open_board`）。
        let shown = self.place.last().copied().or(here).or_else(|| crate::nav::board_here(snap, &l.stage, f64::from(side)));
        // 正看着一整张地图（主地图，或单独打开的地图 / 单张）时连视野中心一起报：没给坐标的卡放这附近（kb-command target.rs `near`）。
        // 取整到世界单位：平移时一点抖动不重发。
        let centre = here.is_none_or(|f| snap.instance(f).is_some_and(kb_domain::board::whole)).then(|| (here, crate::camera::Camera::center_of(view, area.map(f64::from)).map(f64::round)));
        // 盖页下的选中不应悄悄附到当前提问中。显式拖入的卡片跨页保留。
        if (!covers && !zen) || self.overlays.read.half() {
            cx.chat.set_board(self.gesture.sel.cards(), shown, centre);
        }
        // 让开钮：写入落地后判一遍压没压着；正拖着、编辑着的实例报给命令层，AI 排版绕开它们。
        self.room.update(snap, l.stage.board.drawn(), cx.out.busy());
        let mut busy: std::collections::HashSet<Id> = HashSet::new();
        if dragging {
            busy.extend(self.gesture.lifted());
        }
        busy.extend(sizing_inst);
        if let Some(Editing::Card(e)) = &self.editing {
            busy.insert(e.inst);
        }
        if let Some(b) = self.room.busy(busy) {
            cx.out.tell(Request::Busy(b));
        }
        use crate::cross_drop::{Source, Zones};
        let source = if cx.chat.carry_answer(input, theme, dpr) { Some(Source::Answer) }
            else if let Some(selection) = self.overlays.read.drag_source(input, theme, dpr) { Some(selection) }
            else if self.overlays.inbox.carrying() { Some(Source::Inbox) }
            else if self.overlays.list.carrying() { Some(Source::List) }
            else if self.overlays.recall.carrying() { Some(Source::Flash) }
            else if let Some(source) = self.overlays.plan.source() { Some(source) }
            else if self.tray.dragging_cards() { Some(Source::Tray) }
            else if dragging {
                let frame = self.gesture.lifted().iter().any(|id| snap.instance(*id).is_some_and(|i| kb_domain::board::is_frame(snap, i)));
                Some(if frame { Source::Frame } else { Source::Board })
            } else { None };
        let chat = match cx.chat.side(theme, win[0] / dpr) {
            Some(width) => layers::chat_panel(theme, width, win, dpr),
            None => layers::chat_fab(theme, win, dpr),
        };
        cx.nav.zones = Zones {
            source,
            chat: Some(chat),
            beside: if input.pointer.is_some_and(|p| self.ui.top(p) == kb_ui::Layer::BASE) {
                if self.overlays.read.half() {
                    let x = win[0] * self.overlays.read.split_ratio(theme.ui.read.split);
                    Some([x + theme.ui.read.edge_slop * dpr, layers::nav_strip(theme, win, dpr)[3], win[0], win[1]])
                } else if !zen && !covers { Some(area) } else { None }
            } else { None },
            tray: self.tray.panel(theme, area, dpr),
            inbox: (!covers && !zen).then(|| self.toolbar.inbox_at()),
        };
        let zen_nav = layers::zen_nav(&pass, cx.nav);
        self.overlays.read.hide_header(zen_nav);
        let ai_marks = crate::ai_board_view::marks(cx.chat, &self.ai, snap, board, here, theme, dpr);
        let ai_row = crate::ai_board_view::row(&self.ai, cx.chat, snap, here);
        let pane = &mut *cx.chat;
        // 聊天栏的标题链接用白板缓存里的同一份规则（单一来源）。
        if let Some(c) = board.drawn() {
            pane.links.adopt(c.basis.mentions.titles());
        }
        let Self { edges, edge_tags, props, float, stroke_bar, menu, toolbar, sketch, bar, crumbs, back, place, ui: st, ai_measure, room, .. } = self;
        let mut cover_busy = false;
        let pin = page_in(sh, &self.views, &self.comps, &self.import, self.float_windows.has_any(), cx_cmd, cx_space);
        let overlays = &mut self.overlays;
        let tray = &mut self.tray;
        let mut tray_busy = false;
        let mut float_busy = false;
        let mut covered = false;
        // 播放开着：它铺整窗、画在导航之上（PLAY）；从它里面打开的卡片浮窗也在 PLAY 层，压在播放画面上。
        let play = &mut self.play_view;
        let playing = play.shown();
        let full = [0.0, 0.0, win[0], win[1]];
        let idle = kb_ui::Input::default();
        let play_blocked = playing && self.float_windows.has_any();
        let play_in = play_view::In { theme, snap, area: full, win, input: if play_blocked { &idle } else { &input }, root, now, reduced, dpr, layer: PLAY, card: play.hidden().and_then(|i| board.index().rect(i)), hide: None };
        let sounds = Sounds { shapes: Some(self.probe.shapes()), playing: audio_playing };
        let mentions = board.drawn().map(|c| &c.basis.mentions);
        let mut play_busy = false;
        let float_windows = &mut self.float_windows;
        let read_board_picker = &mut self.read_board_picker;
        let read_switch_rect = &mut self.read_switch_rect;
        let portal_picker = &mut self.portal_picker;
        let target_picker = &mut self.target_picker;
        let target_choice = crate::chat::target::choice(pane.target(), snap);
        let mut demo_busy = false;
        let float_in = crate::float_window::In {
            theme,
            snap,
            area: if playing { full } else { area },
            win,
            input: &input,
            root,
            dpr,
            now,
            reduced,
            target: pane.target(),
            space_cfg: cx.space,
            main_board: &cx.cmd.space.default_board,
            sounds,
            layer: if playing { PLAY } else { FLOAT },
            sk: sketch,
            mentions,
            window: Some(&l.window),
        };
        let (fields, out) = layers::run(&pass, st, cx.nav, |ui| {
            if source == Some(Source::Answer) { ui.cursor_hold(kb_ui::Cursor::Grabbing); }
            if let Some(c) = board_held {
                ui.cursor_hold(c);
            }
            // 沉浸时、或盖层页盖住白板时，白板自己的按钮、浮条、工具条、位置栏、张数都退下（桌面盖着，也不该再接指针）。
            covered = zen || covers;
            if !covered {
                ui.layer(LINES, |ui| {
                    edges.frame(ui, theme, board, area, pointer, picked_edge, editing_note, dpr);
                    edge_tags.frame(ui, theme, &board.hits().edge_tags, area, dpr);
                    props.frame(ui, theme, board, dpr);
                    float_busy = float.frame(ui, &float_bar::In { theme, board, snap, selected: picked, d: dpr, side, win, pointer, now, reduced });
                    let bounds = board
                        .picked_stroke_box()
                        .filter(|_| paintable)
                        .map(|b| {
                            let (a, z) = (view.to_screen([b[0], b[1]]), view.to_screen([b[2], b[3]]));
                            [a[0] as f32, a[1] as f32, z[0] as f32, z[1] as f32]
                        });
                    stroke_bar.frame(ui, &crate::stroke_bar::In { theme, bounds, with_cards: !picked.is_empty(), d: dpr, side, win });
                    ui.prims(ai_marks);
                });
                ui.layer(layers::TOOLBAR, |ui| crate::ai_board_view::buttons(ui, ai_row, theme, area, dpr, ai_measure));
                ui.layer(layers::TOOLBAR, |ui| room.buttons(ui, theme, board, area, dpr, ai_measure));
                ui.layer(layers::TOOLBAR, |ui| menu.frame(ui, theme, dpr, [side, 0.0, win[0], win[1]]));
                // 托盘升起时工具条坐在托盘上面（条角上的待整理数要一直点得到）。
                let rise = tray.rise(theme, now, reduced);
                let drop_hover = dragging
                    && l.cursor.is_some_and(|p| {
                        tray.panel(theme, area, dpr).is_some_and(|r| kb_ui::geom::contains(r, p.map(|v| v as f32)))
                    });
                ui.layer(INK, |ui| toolbar.frame(ui, &toolbar::In { theme, area, d: dpr, sk: sketch, rise, dragging }));
                tray_busy = ui.layer(COVER, |ui| tray.frame(ui, &mut overlays.inbox, &pin, drop_hover));
            }
            // 正在拖动的白板卡片叠在托盘与分屏阅读页之上，确保分屏读书时拖摘录卡不会隐形。
            if !drag_prims.is_empty() {
                ui.layer(layers::PAGE, |ui| {
                    let ghost = std::mem::take(&mut drag_prims);
                    if let Some(p) = input.pointer {
                        crate::cross_drop::ghost(ui, &pin, p, ghost);
                    } else {
                        ui.prims(ghost);
                    }
                });
            }
            // 位置栏、右上工具条要在盖层页、聚焦看之前摆：后摆的画在上面。
            layers::bars(ui, theme, pane, bar, &tools, crumbs, snap, view, area, here, place, !back.is_empty(), covered);
            // 读书（沉浸）自己铺满整窗，别的盖层页由这里铺底。
            if covers && !overlays.read.zen() {
                layers::cover_back(ui, theme, win);
            }
            for o in overlays.all() {
                if o.is_open() {
                    cover_busy |= ui.layer(o.layer(), |ui| o.frame(ui, &pin));
                }
            }
            // 分屏白板切换器、浮动小窗与选板弹层按层序画在盖层之上、聊天与导航之下。
            if !zen_nav {
                demo_busy |= overlays.read.side_switch(ui, read_board_picker, read_switch_rect, &crate::read_page::SideSwitch { theme, snap, space: cx.space, main: &cx.cmd.space.default_board, win, dpr, pointer: input.pointer });
            }
            if !playing {
                demo_busy |= float_windows.frame(ui, &float_in);
            }
            portal_picker.frame(ui, theme, dpr, win, input.pointer, snap, cx.space, crate::board_picker::Mode::Move, &crate::board_picker::Choice::Main, None, &cx.cmd.space.default_board);
            demo_busy |= portal_picker.busy();
            target_picker.frame(ui, theme, dpr, win, input.pointer, snap, cx.space, crate::board_picker::Mode::Demo, &target_choice, None, &cx.cmd.space.default_board);
            demo_busy |= target_picker.busy();
            let panels = layers::chat(ui, pane, snap, theme, win, dpr);
            if playing {
                play_busy = play.frame(ui, &play_in);
                demo_busy |= float_windows.frame(ui, &float_in);
            }
            if let Some(n) = drop_n {
                crate::drop_overlay::frame(ui, theme, win, dpr, n);
            }
            // 白板在最底层、最后报：指针不归任何控件和浮层时才轮到它。
            ui.cursor_over(full, board_hover);
            panels
        });
        Some(Drawn { fields, out, covered, busy: demo_busy || play_busy || cover_busy || tray_busy || float_busy })
    }


    /// 第二步，收结果：各层只认自己 id 的事件，落成页面状态的改动和要发的写入；返回要交给收尾（`finish`）的那几样。
    pub(crate) fn take_results(&mut self, cx: &mut Cx, sh: &Shared, d: &Drawn) -> Taken {
        let (theme, snap, here) = (sh.theme, sh.snap, sh.here);
        let (out, covered) = (&d.out, d.covered);
        self.play_view.handle(&out.events, snap, theme);
        if let Some((inst, node, _from)) = self.play_view.take_focus() {
            self.float_windows.open_card(node, Some(inst));
        }
        let float_act = self.float_windows.handle(&out.events, snap, theme, &mut self.sketch);
        let read_side_pick = self.read_board_picker.handle(&out.events);
        if let Some(choice) = self.portal_picker.handle(&out.events) {
            self.portal_choice(cx, &choice);
        }
        if !self.portal_picker.is_open() {
            self.moving.clear();
        }
        if let Some(choice) = self.target_picker.handle(&out.events) {
            cx.chat.pinned = crate::chat::target::pin(&choice);
        }
        if out.events.iter().any(|e| matches!(e, kb_ui::Event::Clicked(i) if *i == kb_ui::id::Id::new(crate::read_page::SIDE_SWITCH))) {
            self.read_board_picker.toggle();
        }
        let pin = page_in(sh, &self.views, &self.comps, &self.import, self.float_windows.has_any(), cx.cmd, cx.space);
        for o in self.overlays.all() {
            if o.is_open() {
                o.handle(&out.events, &pin);
            }
        }
        if let Some((reply, p)) = cx.chat.answer_drop(&out.events, &sh.input)
            && let Some(goal) = crate::cross_drop::target(cx.nav, crate::cross_drop::Source::Answer, p)
            && let Some(req) = reply.request(goal, self.drop_position(cx, goal, p))
        {
            cx.out.send(req);
        }
        self.land_selection(cx);
        self.tray.handle(&out.events, &mut self.overlays.inbox);
        // 盖住白板的页开着时托盘不出（托盘开着去别的页，回来不该还开着）。
        if covered {
            self.tray.close();
        }
        // 托盘右上的小圆钮：去收集盒页。
        if std::mem::take(&mut self.tray.to_page) {
            cx.open = Some(Opens::Inbox);
        }
        self.tray_drops(cx);
        let inbox = &mut self.overlays.inbox;
        inbox.set_tray(self.tray.open);
        // 还在讲的演示板讲完才进收集盒；页没开时也要数待整理几张：快照换了版本就问一次（开着时重取整份）。
        inbox.running(cx.chat.turn.as_ref().and(crate::ai_board::this_turn(cx.chat)).and_then(|(b, _)| kb_domain::demo::frame(snap, b)));
        inbox.sync(snap.rev);
        let ai_click = crate::ai_board_view::clicked(&out.events, snap, here);
        let room_click = self.room.clicked(&out.events);
        cx.chat.inbox_count = (inbox.waiting > 0).then_some(inbox.waiting as u32);
        // 右上"白板 | 目录"：进目录停在眼前这块白板（同聊天"这块白板"认的那一块）。
        // 目录档自己也画这颗钮（点当前那一档照样发事件），所以只认白板露着时的。
        if !covered && crate::board_list::to_list(&out.events) {
            cx.open = Some(Opens::List(cx.chat.board.and_then(|b| b.here)));
        }
        if let Some(o) = cx.nav.clicked(&out.events) {
            // 导航条上的页是并列的：切过去不记来源，来源栈清掉（escape.rs）。
            if o.is_place() {
                self.came_from.clear();
                self.skip_from = true;
            }
            cx.open = Some(o);
        }
        Taken { float_act, read_side_pick, ai_click, room_click }
    }


    /// 第三步，egui：输入框（搜索、聚焦看、聊天栏、盖层页的字段）画在 kb-ui 之上，返回这一帧的打字状态和要不要保存。
    pub(crate) fn type_in(&mut self, cx: &mut Cx, sh: &Shared, sc: &Scene, d: &Drawn) -> Option<Typed> {
        let (theme, win, dpr) = (sh.theme, sh.win, sh.dpr);
        let (out, fields, picker_open, frame) = (&d.out, &d.fields, sc.picker_open, &sc.frame);
        let (cx_cmd, cx_space) = (cx.cmd, cx.space);
        // 就地编辑上一帧占的那块：这一趟按在里面不放焦点；这一趟画到哪重记（没画出来就是空）。
        let keep = self.edit_area();
        self.edit_at = None;
        let l = cx.live.as_deref_mut()?;
        let pin = page_in(sh, &self.views, &self.comps, &self.import, self.float_windows.has_any(), cx_cmd, cx_space);
        let mut done = false;
        let mut send_key = false;
        let play_shown = self.play_view.shown();
        let (pane, search, editing, overlays, float_windows, read_board_picker, portal_picker, target_picker) = (&mut *cx.chat, &mut self.search, &mut self.editing, &mut self.overlays, &mut self.float_windows, &mut self.read_board_picker, &mut self.portal_picker, &mut self.target_picker);
        let (crumbs, edit_at) = (&mut self.crumbs, &mut self.edit_at);
        let mut typed = (false, None);
        let (egui, again) = l.egui.run(&l.window, (out.cursor, out.cursor_held), keep, |ctx| {
            // 顶层焦点仲裁：搜索浮层开着时互斥路由，仅渲染 search_overlay，防止底层输入框 / 弹窗 / 编辑页双消费按键或抢焦。
            if search.open {
                search_overlay::field(ctx, search, theme, win, dpr);
                return;
            }
            // 播放视图铺满整窗时不再渲染底层的面包屑、聊天框与盖层输入框，只保留浮窗卡片打字。
            if play_shown {
                typed = float_windows.keys(ctx, dpr);
                if float_windows.typing() {
                    crate::egui_layer::blur(ctx);
                }
                return;
            }
            // 选白板的弹层开着时只有它的搜索框打字（别的输入框画在最上面，会穿过弹层）。
            if overlays.list.picking() {
                crate::overlays::Overlay::field(&mut overlays.list, ctx, &pin);
                return;
            }
            if picker_open {
                float_windows.field(ctx, theme, dpr);
                read_board_picker.field(ctx, theme, dpr);
                portal_picker.field(ctx, theme, dpr);
                target_picker.field(ctx, theme, dpr);
                return;
            }
            typed = float_windows.keys(ctx, dpr);
            done = match editing.as_mut() {
                // 卡没了（`gone`）也收口：框画不出来的编辑不会一直挂着。
                Some(Editing::Card(e)) => e.gone(l.stage.board.drawn()) || edit::show(ctx, theme, e, frame.edit.as_ref(), dpr, edit_at) == Ending::Commit,
                Some(Editing::Note(n)) => note_edit::show(ctx, n, &l.stage.board, theme, l.stage.view.zoom as f32, dpr, edit_at) == Ending::Commit,
                Some(Editing::Sheet(s)) => sheet_edit::show(ctx, s, &l.stage.board.hits().pills, theme, dpr, edit_at) == Ending::Commit,
                Some(Editing::Name(n)) => name_edit::show(ctx, n, l.stage.board.index().name_rect(n.inst), theme, dpr, edit_at) == Ending::Commit,
                None => false,
            };
            crumbs.field(ctx, theme, dpr);
            send_key = pane.fields(ctx, &fields, theme, dpr);
            // 卡片浮窗正接管键盘时清掉任何可能被 egui 顺手赋上的焦点（如上一帧残留的 Tab 焦移）。
            if float_windows.typing() {
                crate::egui_layer::blur(ctx);
            }
            float_windows.field(ctx, theme, dpr);
            read_board_picker.field(ctx, theme, dpr);
            for o in overlays.all() {
                if o.is_open() {
                    o.field(ctx, &pin);
                }
            }
        });
        Some(Typed { egui, again, typed, done, send_key })
    }
}
