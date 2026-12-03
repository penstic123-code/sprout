//! 白板收到的两种回信：盖层页交回的事（`Effect`）、命令线程的回复（`Reply`）。


use kb_domain::Id;

use crate::{
    board_page::BoardPage,
    edit::Editing, sheet_edit,
    ops::{Reply, Request},
    overlays::Effect,
    page::{Cx, Opens},
    page_view::Origin,
    transfer::Kind,
};

impl BoardPage {
    /// 盖层页交回的事（overlays.rs `Effect`）：只在这里路由；要去哪里交给外壳 `route`（导航跟着亮）。
    pub(crate) fn apply(&mut self, cx: &mut Cx, e: Effect) {
        match e {
            Effect::Send(r) => _ = cx.out.send(r),
            Effect::Open(node, from) => {
                self.finish_edit(cx);
                for o in self.overlays.all() {
                    if o.is_open() {
                        o.blur();
                    }
                }
                self.page.open(node, from);
            }
            Effect::Peek(what) => {
                self.float_windows.peek(cx.snap, what);
                if let Some(l) = cx.live.as_deref() {
                    l.window.request_redraw();
                }
            }
            Effect::Go(to) => cx.open = Some(to),
            Effect::Back => self.back_page(cx),
            Effect::OpenBookBoard { title, region } => {
                if self.float_windows.has_read_open() {
                    self.float_windows.close_read();
                } else {
                    self.float_windows.open_book_board(title, region);
                }
            }
            Effect::PanBoard(space) => {
                let half = self.overlays.read.half();
                let area = self.board_area(cx);
                let Some(l) = cx.live.as_deref_mut() else { return };
                let view_size = l.stage.view.size;
                let (side, target_area) = if half {
                    let s = view_size[0] * f64::from(cx.theme.ui.read.split);
                    (s, [s, 0.0, view_size[0], view_size[1]])
                } else {
                    (area[0], area)
                };
                match space {
                    kb_domain::board::Space::Root(region) => {
                        crate::nav::fit_region(&mut l.stage, cx.snap, cx.theme, cx.space.geometry, region, side);
                    }
                    kb_domain::board::Space::Frame { frame, .. } => {
                        let now = l.start.elapsed().as_secs_f64();
                        let s = &mut l.stage;
                        if let Some(c) = s.board.drawn() {
                            s.camera.open(frame, cx.theme.ai_demo.fill as f64, target_area, &mut s.view, c, now, cx.theme);
                        }
                    }
                }
                self.gesture.sel.clear();
                l.window.request_redraw();
            }
            Effect::Page(view, nav) => self.views.step(view, nav),
            Effect::Light(view, goal) => self.views.set_focus(view, goal),
            Effect::Cell(comp, row, col) => self.editing = sheet_edit::SheetEdit::open(cx.snap, comp, row, col).map(Editing::Sheet),
            Effect::Notice(text) => cx.nav.notice.show(text, true),
            Effect::Say(text, tail) => cx.nav.notice.say(text, tail),
            Effect::ClearImport => self.import = crate::transfer::Phase::Idle,
            Effect::ShowImported(cards) => {
                self.overlays.list.reveal(cards);
                cx.open = Some(Opens::List(None));
            }
            Effect::Gather(ids, bring, to) => {
                cx.out.send(Request::act("gather", serde_json::json!({ "ids": ids, "bring": bring, "region": to.region(), "parent": to.parent() })));
            }
        }
    }

    /// 命令线程的回复。预览偏移（settle）留到白板真画上新快照为止，在 frame 里清（缓存在后台重建，晚几帧）。
    pub(crate) fn reply(&mut self, cx: &mut Cx, reply: Reply) {
        match reply {
            Reply::Created(Some(inst)) => {
                self.start_edit(cx, inst);
                if let Some(Editing::Card(e)) = self.editing.as_mut() {
                    e.created = true;
                }
            }
            Reply::Framed(Some(inst)) => self.start_rename(cx, inst),
            Reply::Pasted(files) => self.drop_files(cx, files, false),
            Reply::Dropped { found, unread } => {
                if let Some(inst) = found {
                    self.jump_instance(cx, inst);
                }
                if unread > 0 {
                    cx.nav.notice.show(format!("{unread} 个文件读不了"), false);
                }
            }
            Reply::Opened { settings, .. } => {
                // 自动链接的门槛给白板的后台缓存：卡面、编辑页、聚焦看的关键词和反链都从那份来。
                if let Some(live) = cx.live.as_mut() {
                    live.stage.board.set_link(settings.link.rule);
                }
                self.sketch.pen = settings.pen.clone();
                cx.chat.width = settings.look.chat_width;
                self.look(&settings);
            }
            Reply::Look(settings) => self.look(&settings),
            // 清点被取消后才到的结果不算数：只有还显示着"清点中"才接"等确认"。
            Reply::Transfer(Kind::Import, phase) => {
                if !matches!(phase, crate::transfer::Phase::Confirm(_)) || self.import == crate::transfer::Phase::Scanning {
                    self.import = phase;
                }
            }
            Reply::Transfer(Kind::Export, phase) => self.overlays.settings.export.phase = phase,
            Reply::Found(q, hits, chats) => {
                let here = cx.live.as_deref().and_then(|l| l.stage.camera.here());
                self.search.found(q, hits, chats, cx.snap, cx.theme, here);
            }
            Reply::MapViews(list) => {
                for mv in list {
                    self.map_ord.insert(mv.map.clone(), mv.ord);
                    self.map_views.insert(mv.map.clone(), mv);
                }
            }
            Reply::Read(name, v, tag) => {
                if name == "map" && self.new_map_tag == Some(tag) {
                    self.new_map_tag = None;
                    if let Some(fid) = v["frame"].as_str().and_then(|s| s.parse::<Id>().ok()) {
                        self.pending_map = Some(fid);
                    }
                }
                for o in self.overlays.all() {
                    o.reply(name, &v, tag);
                }
            }
            // 调色盘跳过了手写的、解析不了的覆盖：一句安静的状态告诉用户这几张没改。
            Reply::Restyled { skipped } if skipped > 0 => cx.nav.notice.show(format!("{skipped} 张卡的样式是手写的，没有改"), false),
            Reply::Rewrote { node, ok } => {
                self.page.rewrote(node, ok);
                self.focus.rewrote(node, ok);
            }
            Reply::Drafted(Some(node)) => {
                self.page.open(node, Origin::Inbox);
                self.page.created();
            }
            Reply::Sessions(..) | Reply::Proposals(_) | Reply::Turn { .. } | Reply::Ai(_) | Reply::Canvas { .. } | Reply::Component { .. } | Reply::AiChanged(_) | Reply::Failed(_) | Reply::Said(_) | Reply::Restored(_) | Reply::NoModel(_) | Reply::Organize(_) => unreachable!("聊天的回复和失败的话外壳已经收走（window.rs `reply`）"),
            Reply::Restyled { .. } | Reply::Created(None) | Reply::Framed(None) | Reply::Drafted(None) | Reply::Done | Reply::Stats { .. } => {}
        }
    }
}
