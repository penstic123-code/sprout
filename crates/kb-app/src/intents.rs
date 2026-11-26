//! 白板页面各层画完后的意图分发：浮条、右键菜单、底部工具条、建议线按钮、提议按钮、面包屑、搜索浮层、右上角工具条（聚焦、树状图）、聊天栏。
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

impl BoardPage {
    /// 工具层刚画完、egui 还没画时：调色盘点了一块（选中的卡和框一起改，一次动作），底部工具条换了工具、调了画笔。
    /// 工具条上要整个 Cx 的事（建文字、便签、框，选图片，撤销）原样返回，留到 `intents` 里做。
    pub fn tool_intents(&mut self, out: &mut Outbox, events: &[Event], theme: &Theme, rev: u64) -> Option<toolbar::Act> {
        // 浮条：选项写进样式（一次命令）；操作（连线、删除……）留到 intents 里做（要整个 Cx）。
        for it in self.float.handle(events, theme, rev) {
            match it {
                float_bar::Out::Edit(edit) => _ = out.send(Request::Restyle { ids: self.float.target_set().clone(), edit }),
                float_bar::Out::Act(act) => self.todo.push((act, self.float.targets(), self.float.single())),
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
        }
    }

    /// 工具条上点的建东西 / 撤销：文字落在白板露出来的正中，便签同快捷键 N，框收起选中的卡，图片先开选文件框（选完在 `intents` 开头放上去）。
    fn tool(&mut self, cx: &mut Cx, it: toolbar::Act) {
        match it {
            toolbar::Act::NewText => {
                let a = self.board_area(cx);
                let Some(l) = cx.live.as_deref() else { return };
                let pos = l.stage.view.to_world([(a[0] + a[2]) / 2.0, (a[1] + a[3]) / 2.0]);
                self.create_at(cx, pos, Some(crate::canvas::TEXT), None);
            }
            toolbar::Act::Sticky => self.new_sticky(cx),
            toolbar::Act::Frame => self.frame_selected(cx),
            toolbar::Act::Image => self.images.open(),
            toolbar::Act::Undo => _ = cx.out.send(Request::Undo),
        }
    }

    /// 这一帧画完后：建议线、提议、面包屑、新建卡、工具条、搜索、要预览的历史版本、聊天栏。crumbs：面包屑有几段。
    pub fn intents(&mut self, cx: &mut Cx, out: &Output, send_key: bool, crumbs: usize, tool: Option<toolbar::Act>) {
        if let Some(files) = self.images.take() {
            self.drop_files(cx, files, false);
        }
        if let Some(it) = self.edges.handle(&out.events) {
            let (s, confirm) = match it {
                edge_bar::Intent::Confirm(s) => (s, true),
                edge_bar::Intent::Reject(s) => (s, false),
            };
            cx.out.send(Request::Restate { from: s.from, to: s.to, ty: s.ty, confirm });
        }
        if let Some((key, accept)) = self.props.handle(&out.events) {
            cx.out.send(Request::resolve(key, accept));
        }
        if let Some(level) = self.crumbs.handle(&out.events, crumbs.saturating_sub(1)) {
            self.fly_out(cx, level);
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
        if let Some(node) = self.search.picked.take() {
            self.jump(cx, node);
            self.search.close();
        }
        if let Some(session) = self.search.picked_chat.take() {
            self.pane.unfold();
            cx.out.send(self.pane.open_session(session));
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
            cx.out.send(Request::Search(q));
        }
        for (region, rev) in self.pane.previews.take_wanted() {
            cx.out.send(Request::Canvas { region, rev });
        }
        for (id, rev) in self.pane.previews.take_wanted_cards() {
            cx.out.send(Request::Component { id, rev });
        }
        // 新对话的活跃区域只在真发消息时算（扫全部根实例）；聊天栏宽度按点之前的算。
        let (side, snap) = (self.side_width(cx), cx.snap);
        let stage = cx.live.as_deref().map(|l| &l.stage);
        let intents = self.pane.handle(out, send_key, self.ui.link_at(), || stage.and_then(|s| region_here(snap, s, side)));
        let any = !intents.is_empty() || !out.events.is_empty();
        for it in intents {
            match it {
                Intent::Send(req) => _ = cx.out.send(req),
                Intent::Focus(region) => self.focus_region(cx, region),
                Intent::Jump(node) => self.jump(cx, node),
                Intent::Keep(to, starts) => _ = cx.out.send(Request::Keep(self.pane.keep_args(to, &starts))),
            }
        }
        if let (true, Some(l)) = (any, cx.live.as_deref()) {
            l.window.request_redraw();
        }
    }
}

/// TODO（S1 留下）：沉浸编辑页的"⋯"和收集盒新纸的语音、附件钮（图片钮 E4 已接：page_view.rs 开选文件框插进纸里）。
/// "⋯"里放什么还没定（删除、移到、导出……要先有菜单项和命令）；附件要先定"非媒体文件进笔记"怎么写（attach 只收图片音视频），
/// 语音要录音（还没有采集）。有了就在这里发 Request，钮已经接到这条路上。
pub fn page_shell_todo(_it: crate::page_shell::Intent) {}
