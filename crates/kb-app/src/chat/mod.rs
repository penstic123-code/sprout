//! 聊天栏的状态和一帧的流程：取流式事件（不阻塞）→ kb-ui 画（view.rs）→ egui 输入框（input.rs）→ 点了什么变成请求。
//! 写入和读盘都发给命令线程（ops.rs），这里只持有界面要的东西。

pub mod input;
pub mod links;
mod model;
pub mod preview;
mod view;

use std::{
    collections::{HashMap, HashSet},
    sync::Arc,
};

use kb_ai::{SessionEvent, Status, TurnHandle};
use kb_domain::{Id, Message, Session, Snapshot};
use kb_scene::{draw::Rect, ui::Proposed};
use kb_theme::Theme;
use kb_ui::{Event, Output, Ui, UiState};

pub use crate::ai::AiInfo;
use crate::{ai, measure::Measure, ops::Request};
pub use model::Entry;
pub use view::Fields;

#[derive(Default)]
pub struct ChatPane {
    pub entries: Vec<Entry>,
    /// 当前会话；None = 新对话（发第一句时才建）。
    pub session: Option<Session>,
    /// 每个会话的活跃区域（AI 每轮带它的概要）；新会话默认当前视口所在的区域。
    pub canvas: HashMap<Id, Id>,
    pub turn: Option<TurnHandle>,
    pub draft: String,
    pub key_draft: String,
    pub folded: bool,
    pub settings: bool,
    /// 会话列表（从旧到新）和它的面板开没开。
    pub sessions: Vec<Session>,
    pub history: bool,
    pub ai: AiInfo,
    /// 上一轮的结束状态（没有密钥、离线……显示在角上）。
    pub status: Option<Status>,
    pub ui: UiState,
    pub measure: Measure,
    pub previews: preview::Previews,
    /// 改画最新版的嵌入白板（按条目序号）；换会话就清空。
    pub latest: HashSet<usize>,
    /// 这一帧聊天栏占的地方（物理像素）：落在这里的鼠标不给白板。
    pub hits: Vec<Rect>,
    /// 下一帧把键盘焦点放进消息输入框。
    pub focus_draft: bool,
    /// 标题自动链接：匹配规则和点开的预览。
    pub links: links::Links,
    /// 草稿框里现在有几行（egui 排完版才知道，view.rs 下一帧按它留框高）。
    pub draft_rows: u32,
}

/// 一帧里点出来的、要窗口去做的事。
pub enum Intent {
    Send(Request),
    /// 白板聚焦到这块区域。
    Focus(Id),
    /// 白板上找到这张卡（预览面板的标题被点了）。
    Jump(Id),
}

impl ChatPane {
    pub fn opened(&mut self, session: Option<Session>, messages: &[Message], sessions: Vec<Session>, ai: AiInfo) {
        self.sessions = sessions;
        self.entries = model::from_messages(messages);
        self.latest.clear();
        self.session = session;
        self.ai = ai;
    }

    /// 还没处理的新主题提议（白板圈虚线框用）：`id` 是条目序号，`resolve` 认它。
    pub fn proposed(&self) -> Vec<Proposed<'_>> {
        let mut out = Vec::new();
        for (id, e) in self.entries.iter().enumerate() {
            if let Entry::Proposal { accepted: false, declined: false, members, .. } = e {
                out.push(Proposed { id, members });
            }
        }
        out
    }

    /// 确认（`accept`）或拒绝（`decline`）第 i 条待确认：聊天栏的按钮和白板的虚线框共用这一个入口。
    /// 条目先标成已处理（按钮、虚线框立刻消失；撤销后重开会话会再出现）。
    pub fn resolve(&mut self, i: usize, accept: bool) -> Option<Request> {
        let Some(Entry::Proposal { message, index, accepted: accepted @ false, declined: declined @ false, .. }) = self.entries.get_mut(i) else { return None };
        let (message, index) = (*message, *index);
        if accept {
            *accepted = true;
            Some(Request::Accept { message, index })
        } else {
            *declined = true;
            Some(Request::Decline { message, index })
        }
    }

    pub fn over(&self, p: [f64; 2]) -> bool {
        let p = [p[0] as f32, p[1] as f32];
        self.hits.iter().any(|r| p[0] >= r[0] && p[0] < r[2] && p[1] >= r[1] && p[1] < r[3])
    }

    /// 一轮开始：新会话的标题和活跃区域在这时记下。
    pub fn started(&mut self, session: Session, turn: TurnHandle, canvas: Option<Id>) {
        if let Some(c) = canvas {
            self.canvas.entry(session.id).or_insert(c);
        }
        if !self.sessions.iter().any(|s| s.id == session.id) {
            self.sessions.push(session.clone());
        }
        if self.session.as_ref().is_none_or(|s| s.id != session.id) {
            self.session = Some(session);
        }
        self.turn = Some(turn);
    }

    /// 取走已经到的流式事件（不阻塞）。返回这一轮改白板的操作（要记进撤销历史）。
    pub fn poll(&mut self) -> Vec<Vec<String>> {
        let mut actions = Vec::new();
        let Some(turn) = &self.turn else { return actions };
        let events: Vec<SessionEvent> = turn.events.try_iter().collect();
        for ev in events {
            actions.extend(self.apply(ev));
        }
        actions
    }

    /// 并进一个流式事件；一轮结束时记下状态、放下这一轮。返回这一轮改白板的操作。
    pub fn apply(&mut self, ev: SessionEvent) -> Option<Vec<String>> {
        let (ops, done) = model::apply(&mut self.entries, ev);
        if let Some(s) = done {
            self.status = Some(s);
            self.turn = None;
        }
        ops
    }

    /// 一帧：画聊天栏，跑 egui 输入框之前先把 kb-ui 的部分画完。art 给嵌入白板的画面。
    pub fn frame(&mut self, ui: &mut Ui, snap: &Arc<Snapshot>, theme: &Theme, win: [f32; 2], dpr: f32) -> Fields {
        // 只取嵌入白板的（区域、版本）（不复制整段消息文字）：art 闭包要在 view::draw 借走 self 时还能用。
        let refs: Vec<Option<(bool, Id, u64)>> = self
            .entries
            .iter()
            .map(|e| match e {
                Entry::Canvas { region, rev } => Some((true, *region, *rev)),
                Entry::Component { component, rev, .. } => Some((false, *component, *rev)),
                _ => None,
            })
            .collect();
        self.links.sync(snap);
        let latest = self.latest.clone();
        let chat_canvas = theme.ui_style("chat_canvas", &[]);
        let margin = chat_canvas.size[0] * dpr;
        let bottom = (chat_canvas.tag.size * chat_canvas.tag.line_height + chat_canvas.padding) * dpr;
        let mut previews = std::mem::take(&mut self.previews);
        let mut art = |i: usize, size: [f32; 2]| match refs.get(i) {
            Some(Some((true, region, rev))) => previews.art(snap, theme, *region, *rev, latest.contains(&i), size, margin, bottom, dpr as f64),
            Some(Some((false, comp, rev))) => previews.card(snap, theme, *comp, *rev, size, dpr),
            _ => None,
        };
        let fields = view::draw(ui, self, theme, win, dpr, snap, &mut art);
        previews.sweep();
        self.previews = previews;
        fields
    }

    /// egui 输入框；返回是否按了回车要发送。
    pub fn fields(&mut self, ctx: &egui::Context, f: &Fields, theme: &Theme, dpr: f32) -> bool {
        let focus = std::mem::take(&mut self.focus_draft);
        let mut send = false;
        if let Some(r) = f.draft {
            (send, self.draft_rows) = input::draft(ctx, &mut self.draft, r, theme, dpr, focus);
        }
        if let Some(r) = f.key {
            input::key(ctx, &mut self.key_draft, r, theme, dpr, self.ai.key_tail.as_deref());
        }
        send
    }

    /// kb-ui 的事件 → 要做的事。canvas_here：新对话时的活跃区域（当前视口所在的区域）。
    pub fn handle(&mut self, out: &Output, send_key: bool, canvas_here: Option<Id>) -> Vec<Intent> {
        let mut todo = Vec::new();
        let is = |e: &Event, name: &str| matches!(e, Event::Clicked(i) if *i == view::id(name));
        let mut send = send_key && self.turn.is_none();
        for e in &out.events {
            if is(e, "send") {
                match &self.turn {
                    Some(t) => t.cancel(),
                    None => send = true,
                }
            } else if is(e, "new") {
                self.turn = None; // 丢掉句柄就停掉这一轮（TurnHandle 的 drop）
                self.session = None;
                self.entries.clear();
                self.latest.clear();
                self.status = None;
                self.focus_draft = true;
            } else if is(e, "fold") || is(e, "unfold") {
                self.folded = !self.folded;
            } else if is(e, "settings") {
                self.settings = !self.settings;
                self.history &= !self.settings;
            } else if is(e, "history") {
                self.history = !self.history;
                self.settings &= !self.history;
            } else if is(e, "key-save") && !self.key_draft.trim().is_empty() {
                todo.push(Intent::Send(Request::SetKey(std::mem::take(&mut self.key_draft))));
            } else if is(e, "key-clear") {
                todo.push(Intent::Send(Request::ClearKey));
            } else if let Event::Picked(id, i) = *e {
                if id == view::id("list").part("link") {
                    self.links.open(i as u32, self.ui.link_at());
                } else if id == view::id("link-preview").part("away") {
                    self.links.close();
                } else if id == view::id("link-preview").part("title") {
                    todo.extend(self.links.close().map(Intent::Jump));
                } else if id == view::id("model") {
                    if let Some(m) = self.ai.choices.get(i) {
                        todo.push(Intent::Send(Request::SetModel(m.clone())));
                    }
                } else if id == view::id("organize") {
                    if let Some(t) = ai::organize_choices(&self.ai.organize).get(i) {
                        todo.push(Intent::Send(Request::SetOrganize(t.clone())));
                    }
                } else if id == view::id("sessions") {
                    // 列表是新的在上；点一个就打开它，面板收起。
                    if let Some(s) = self.sessions.iter().rev().nth(i) {
                        self.turn = None;
                        self.history = false;
                        self.status = None;
                        todo.push(Intent::Send(Request::Open(Some(s.id))));
                    }
                } else if id == view::id("list").part("now") {
                    // 预览卡角上的"当前"：切到最新版，再点切回。
                    if !self.latest.remove(&i) {
                        self.latest.insert(i);
                    }
                } else if id == view::id("list").part("accept") {
                    todo.extend(self.resolve(i, true).map(Intent::Send));
                } else if let (true, Some(Entry::Canvas { region, .. })) = (id == view::id("list"), self.entries.get(i)) {
                    todo.push(Intent::Focus(*region));
                }
            }
        }
        if send && !self.draft.trim().is_empty() {
            let text = std::mem::take(&mut self.draft).trim().to_string();
            let session = self.session.as_ref().map(|s| s.id);
            let canvas = session.and_then(|s| self.canvas.get(&s).copied()).or(canvas_here);
            self.entries.push(Entry::User(text.clone()));
            self.status = None;
            todo.push(Intent::Send(Request::Say { session, canvas, text }));
        }
        todo
    }
}
