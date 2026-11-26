//! 聊天栏的状态和一帧的流程：取流式事件（不阻塞）→ kb-ui 画（view.rs）→ egui 输入框（input.rs）→ 点了什么变成请求。
//! 写入和读盘都发给命令线程（ops.rs），这里只持有界面要的东西。
//! 选取模式：每轮（一句用户的话 + 跟着的回答）可选，选好后"做成白板" / "放进收集盒"报成 `Intent::Keep`。

pub mod input;
pub mod links;
mod model;
pub mod preview;
mod view;

use std::{
    collections::{BTreeSet, HashMap, HashSet},
    sync::Arc,
};

use kb_ai::{SessionEvent, Status, TurnHandle};
use kb_domain::{Id, Message, Session, Snapshot};
use kb_scene::{draw::Rect, ui::Proposed};
use kb_theme::Theme;
use kb_ui::{Event, Output, Ui};

pub use crate::ai::AiInfo;
use crate::{ai, measure::Measure, ops::Request};
pub use model::Entry;
pub use view::Fields;

#[derive(Default)]
pub struct ChatPane {
    pub entries: Vec<Entry>,
    /// 条目整体换掉（打开会话、新对话）时加一：kb-ui 的消息排版缓存按它和长度认消息，不逐帧哈希全文（chat_list.rs）。
    /// 同一 epoch 里条目只在末尾追加、最后一条只会变长（model::apply）。
    pub epoch: u64,
    /// 当前会话；None = 新对话（发第一句时才建）。
    pub session: Option<Session>,
    /// 每个会话的活跃区域（AI 每轮带它的概要）；新会话默认当前视口所在的区域。
    pub canvas: HashMap<Id, Id>,
    pub turn: Option<TurnHandle>,
    /// 停掉或放下、还没收到 Done 的轮：只等它最后的 Action（已写进库的改动要进撤销历史），收到 Done 就丢掉。
    pub ending: Vec<TurnHandle>,
    /// 放下的轮还没收到 Done 时用户又说的一句：话先显示，等它们都收尾（最多 cancel_poll_secs）才发出去。
    /// 这样同一会话里不会两轮同时写消息，撤销历史也按先后记。
    pub waiting: Option<Request>,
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
    pub measure: Measure,
    pub previews: preview::Previews,
    /// 改画最新版的嵌入白板（按条目序号）；换会话就清空。
    pub latest: HashSet<usize>,
    /// 下一帧把键盘焦点放进消息输入框。
    pub focus_draft: bool,
    /// 标题自动链接：匹配规则和点开的预览。
    pub links: links::Links,
    /// 草稿框里现在有几行（egui 排完版才知道，view.rs 下一帧按它留框高）。
    pub draft_rows: u32,
    /// 选取模式开着没有，选中了哪几轮（每轮开头那句用户的话在 entries 里的下标）。
    pub picking: bool,
    pub picked: BTreeSet<usize>,
    /// 收集盒里有待整理的：收起后圆钮角上亮黄点。收集盒还没有数据层（S2a），现在没人置它，截图里手动置。
    pub inbox_waiting: bool,
}

/// 选中的几轮送到哪。
#[derive(Clone, Copy, Debug)]
pub enum Keep {
    Board,
    Inbox,
}

impl Keep {
    /// keep 命令的 to 参数。
    fn word(self) -> &'static str {
        match self {
            Keep::Board => "board",
            Keep::Inbox => "inbox",
        }
    }
}

/// 一帧里点出来的、要窗口去做的事。
pub enum Intent {
    Send(Request),
    /// 白板聚焦到这块区域。
    Focus(Id),
    /// 白板上找到这张卡（预览面板的标题被点了）。
    Jump(Id),
    /// 选取模式里选好的几轮（每轮开头的条目下标，从前到后）送去做成白板 / 放进收集盒。
    Keep(Keep, Vec<usize>),
}

impl ChatPane {
    /// 切到这个会话（会话列表和搜索浮层共用）：丢掉在跑的一轮、收起列表，请求读它的消息。
    pub fn open_session(&mut self, s: Id) -> Request {
        self.drop_turn();
        self.unqueue();
        self.history = false;
        self.status = None;
        Request::Open(Some(s))
    }

    /// keep 命令的参数：选中的几轮（每轮开头的条目下标）各一问一答，去向 to。
    pub fn keep_args(&self, to: Keep, starts: &[usize]) -> serde_json::Value {
        serde_json::json!({ "to": to.word(), "turns": model::turns(&self.entries, starts) })
    }

    /// 展开聊天面板（导航的"设置"也用）。
    pub fn unfold(&mut self) {
        self.folded = false;
    }

    /// 设置面板和会话列表同一时刻只开一个。
    pub fn set_settings(&mut self, on: bool) {
        self.settings = on;
        self.history &= !on;
    }

    /// 第 i 条属于哪一轮：它前面（含它）最近的一句用户的话；开头没有用户的话的条目算第 0 轮。
    pub fn turn_of(&self, i: usize) -> usize {
        self.entries[..=i].iter().rposition(|e| matches!(e, Entry::User(_))).unwrap_or(0)
    }

    /// 开 / 关选取模式；关的时候清掉选中的，开的时候收起过去的对话和设置。
    fn set_picking(&mut self, on: bool) {
        self.picking = on;
        self.picked.clear();
        if on {
            self.history = false;
            self.settings = false;
        }
    }

    pub fn set_history(&mut self, on: bool) {
        self.history = on;
        self.settings &= !on;
        if on {
            self.set_picking(false);
        }
    }

    pub fn opened(&mut self, session: Option<Session>, messages: &[Message], sessions: Vec<Session>, ai: AiInfo) {
        self.sessions = sessions;
        self.entries = model::from_messages(messages);
        self.epoch += 1;
        self.latest.clear();
        self.session = session;
        self.ai = ai;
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

    /// 取走已经到的流式事件（不阻塞）。返回要发给命令线程的请求：改白板的操作（`Record`，进撤销历史，
    /// 包括已放下的轮最后发来的），和放下的轮都收尾后才放行的那句话（排在它们的 `Record` 后面）。
    pub fn poll(&mut self) -> Vec<Request> {
        let mut out = Vec::new();
        self.ending.retain(|t| {
            for ev in t.events.try_iter() {
                match ev {
                    SessionEvent::Action(ops) => out.push(Request::Record(ops)),
                    SessionEvent::Done(_) => return false,
                    _ => {}
                }
            }
            true
        });
        if self.ending.is_empty() {
            out.extend(self.waiting.take());
        }
        let Some(turn) = &self.turn else { return out };
        let events: Vec<SessionEvent> = turn.events.try_iter().collect();
        for ev in events {
            out.extend(self.apply(ev).map(Request::Record));
        }
        out
    }

    /// 离开这个会话（新对话、换会话）：还在排队的那句没发出去，放回草稿框，不丢。
    fn unqueue(&mut self) {
        if let Some(Request::Say { text, .. }) = self.waiting.take() {
            self.draft = text;
        }
    }

    /// 放下这一轮（停、新对话、换会话）：立起取消，接收端留到收到 Done 为止，这一轮已写进库的改动照样进撤销历史。
    fn drop_turn(&mut self) {
        if let Some(t) = self.turn.take() {
            t.cancel();
            self.ending.push(t);
        }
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

    /// 一帧：画聊天栏，跑 egui 输入框之前先把 kb-ui 的部分画完。art 给嵌入白板的画面；proposals 是还没点的整理提议（App 上那一份），不在里面的就是点过了。
    pub fn frame(&mut self, ui: &mut Ui, snap: &Arc<Snapshot>, theme: &Theme, win: [f32; 2], dpr: f32, proposals: &[Proposed]) -> Fields {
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
        let fields = view::draw(ui, self, theme, win, dpr, snap, proposals, &mut art);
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

    /// kb-ui 的事件 → 要做的事。link_at：被点的链接文字的位置（`UiState::link_at`）；canvas_here：新对话时的活跃区域（当前视口所在的区域），只在真发消息时才算。
    pub fn handle(&mut self, out: &Output, send_key: bool, link_at: Rect, canvas_here: impl FnOnce() -> Option<Id>) -> Vec<Intent> {
        let mut todo = Vec::new();
        let is = |e: &Event, name: &str| matches!(e, Event::Clicked(i) if *i == view::id(name));
        let mut send = send_key && self.turn.is_none();
        for e in &out.events {
            if is(e, "send") {
                if self.turn.is_some() {
                    // 界面当场显示已停；后台的 Action、Done 由 ending 收。
                    self.drop_turn();
                    self.apply(SessionEvent::Done(Status::Cancelled));
                } else {
                    send = true;
                }
            } else if is(e, "new") {
                self.drop_turn();
                self.unqueue();
                self.session = None;
                self.entries.clear();
                self.epoch += 1;
                self.latest.clear();
                self.status = None;
                self.history = false;
                self.focus_draft = true;
            } else if is(e, "fold") || is(e, "unfold") {
                self.folded = !self.folded;
            } else if is(e, "pick") {
                self.set_picking(!self.picking);
            } else if is(e, "keep-board") || is(e, "keep-inbox") {
                let to = if is(e, "keep-board") { Keep::Board } else { Keep::Inbox };
                todo.push(Intent::Keep(to, self.picked.iter().copied().collect()));
                self.set_picking(false);
            } else if is(e, "history") {
                self.set_history(!self.history);
            } else if is(e, "key-save") && !self.key_draft.trim().is_empty() {
                todo.push(Intent::Send(Request::SetKey(std::mem::take(&mut self.key_draft))));
            } else if is(e, "key-clear") {
                todo.push(Intent::Send(Request::ClearKey));
            } else if let Event::Picked(id, i) = *e {
                if id == view::id("list").part("link") {
                    self.links.open(i as u32, link_at);
                } else if id == view::id("list").part("pick") {
                    let turn = self.turn_of(i);
                    if !self.picked.remove(&turn) {
                        self.picked.insert(turn);
                    }
                } else if id == view::id("link-preview").part("away") {
                    self.links.close();
                } else if id == view::id("link-preview").part("title") {
                    todo.extend(self.links.close().map(Intent::Jump));
                } else if id == view::id("model") || id == view::id("routine-model") {
                    let task = if id == view::id("model") { kb_ai::Task::Chat } else { kb_ai::Task::Routine };
                    if let Some(m) = self.ai.choices.get(i) {
                        todo.push(Intent::Send(Request::SetModel(task, m.clone())));
                    }
                } else if id == view::id("organize") {
                    if let Some(t) = ai::organize_choices(&self.ai.organize).get(i) {
                        todo.push(Intent::Send(Request::SetOrganize(t.clone())));
                    }
                } else if id == view::id("sessions") {
                    // 列表是新的在上；点一个就打开它，面板收起。
                    if let Some(s) = self.sessions.iter().rev().nth(i).map(|s| s.id) {
                        todo.push(Intent::Send(self.open_session(s)));
                    }
                } else if id == view::id("list").part("now") {
                    // 预览卡角上的"当前"：切到最新版，再点切回。
                    if !self.latest.remove(&i) {
                        self.latest.insert(i);
                    }
                } else if id == view::id("list").part("accept") {
                    if let Some(Entry::Proposal { message, index, .. }) = self.entries.get(i) {
                        todo.push(Intent::Send(Request::resolve((*message, *index), true)));
                    }
                } else if let (true, Some(Entry::Canvas { region, .. })) = (id == view::id("list"), self.entries.get(i)) {
                    todo.push(Intent::Focus(*region));
                }
            }
        }
        if send && self.waiting.is_none() && !self.draft.trim().is_empty() {
            let text = std::mem::take(&mut self.draft).trim().to_string();
            let session = self.session.as_ref().map(|s| s.id);
            let canvas = session.and_then(|s| self.canvas.get(&s).copied()).or_else(canvas_here);
            self.entries.push(Entry::User(text.clone()));
            self.status = None;
            let say = Request::Say { session, canvas, text };
            if self.ending.is_empty() {
                todo.push(Intent::Send(say));
            } else {
                self.waiting = Some(say);
            }
        }
        todo
    }
}
