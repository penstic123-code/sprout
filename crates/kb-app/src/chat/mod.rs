//! 聊天栏的状态和一帧的流程：取流式事件（不阻塞）→ kb-ui 画（view.rs）→ egui 输入框（input.rs）→ 点了什么变成请求。
//! 写入和读盘都发给命令线程（ops.rs），这里只持有界面要的东西。
//! 选取模式：每轮（一句用户的话 + 跟着的回答）可选，选好后"做成白板" / "放进收集盒"报成 `Intent::Keep`。

mod derived;
pub mod input;
pub mod links;
mod looking;
mod model;
pub mod organize;
pub mod preview;
pub mod target;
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
use crate::{measure::Measure, ops::{Reply, Request}};
pub use model::{DemoStep, Entry};
pub use view::Fields;

#[derive(Default)]
pub struct ChatPane {
    /// 状态行整理钮的状态和小面板。
    pub organize: organize::Organize,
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
    pub folded: bool,
    /// 上一帧窗口是不是窄到该自动收起（`fit`）；只在由宽变窄的那一帧收。
    pub narrow: bool,
    /// 用户拖过的宽（逻辑像素；None = 主题默认）。拖完存进设置 `[chat] width`，开机从设置读回。
    pub width: Option<f32>,
    /// 内边缘的抓手这一帧刚松手（`handle` 把宽存盘）。
    pub width_done: bool,
    /// 拖宽这一阵面板宽变了多少（逻辑像素，正 = 变宽）：白板页取走后把镜头挪半个，露出来那块的中心点不动（`take_shift`）。
    pub shift: f32,
    /// 白板最近一次交来的选中（实例 / 区域 id，排好序，`set_board`）：选中变了才让小片重新跟着走。
    pub selection: Vec<Id>,
    /// 白板页这一帧交来的（`set_board`）：在白板页上 = Some（里面是眼前这块白板）。外壳每帧 `pump` 先清掉，
    /// 别的页不交，小片和菜单里的"这块白板"就不出（选中归白板，不留到别的页上）。
    pub board: Option<BoardNow>,
    /// 上次告诉命令线程的现状（looking.rs）。
    pub(crate) viewed: kb_bridge::View,
    /// 输入框上方这一帧真画出来的小片对应的 id（按屏上顺序，view.rs 每帧写）：× 和发送都按它认。已不在快照里的 id 不在其中。
    pub shown: Vec<Id>,
    /// 选中里被小片的 × 去掉（或已随上一句发出去）的：选中一变就清空，小片重新跟着选中走。
    pub dismissed: HashSet<Id>,
    /// 目标白板（星芒钮）：每条消息都带给模型；一直有效，直到用户换或清（target.rs）。
    pub target: kb_ai::Target,
    pub picker: target::Picker,
    /// 会话列表（从旧到新）和它的面板开没开。
    pub sessions: Vec<Session>,
    pub history: bool,
    pub ai: Arc<AiInfo>,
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
    /// 收集盒待整理的条数：收起后圆钮角上亮黄点（数和入口在白板工具条的收集盒钮上）。None = 没有待整理的（不造数）。
    pub inbox_count: Option<u32>,
    /// 整理会话里还没点的提议：命令线程每次改完从库里读回来，白板的虚线框和聊天栏的按钮都读这一份。
    pub proposals: Vec<Proposed>,
    /// 状态点被点了：外壳这一帧之后打开设置页（`take_settings`）。
    pub settings: bool,
    /// 最近一轮 AI 在用户白板上改的（「AI 改了 N 张」，turn_changes.rs）：收在聊天栏（外壳的），回复到的时候开着哪一页都不丢；
    /// 白板页在被改的那块板上出那条（ai_board_view.rs），保留或撤回时清掉。
    pub changed: Option<crate::turn_changes::Changed>,
    /// 整理结果小卡（按它所在消息的 id 记）：展开了列出动过的卡的（这一次打开期间的）、整轮已撤掉的（每次打开会话从操作日志读回）。
    pub result_open: HashSet<Id>,
    /// 列表里从快照派生的表（derived.rs），版本没变就沿用。
    pub derived: Option<derived::Derived>,
    pub reverted: HashSet<Id>,
    /// 待收卡的条目（`Entry::Suggest`）上一帧画出的卡：按条目序号，（笔记 id，收下了没有），点钮时按它找卡。
    pub suggested: Vec<Vec<(Id, bool)>>,
    /// 整理刚跑完而正开着"整理"会话：下一次 `pump` 重新打开它，新的结果小卡才会出现。
    pub reload: bool,
    /// 同一份提议给视图出数用（`proposals` 每次换都要同步，所以只经 `set_proposals` 改）。
    pub pending: crate::views::Waiting,
}

/// 白板页这一帧交给聊天栏的东西（选中另交，见 `set_board`）。
#[derive(Clone, Copy, Debug, Default)]
pub struct BoardNow {
    /// 眼前这块白板：在框里是那个框实例，在根空间是视口中心落在的区域（nav.rs `region_here`）。
    pub here: Option<Id>,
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
    /// 打开这块板（步骤块的 board：演示板枢纽卡，或目标白板的区域 / 框实例；点了聊天里的演示条）。
    Demo(Id),
    /// 点了聊天栏底部的星芒片「演示白板 / 目标白板」：收集盒独立演示板弹弹窗，主白板上的直接跳转。
    OpenTarget(kb_ai::Target),
    /// 演示条上点了一步：打开那块板、飞到这一步的卡（节点 id）、重放出场。
    Step { board: Id, cards: Vec<Id> },
    /// 白板上找到这张卡（预览面板的标题被点了）。
    Jump(Id),
    /// 选取模式里选好的几轮（每轮开头的条目下标，从前到后）送去做成白板 / 放进收集盒。
    Keep(Keep, Vec<usize>),
    /// 一次可撤销的操作已发出：页面在全局状态条说这句，带撤销图标（点了等于 Ctrl+Z）。
    Said(String),
}

impl ChatPane {
    /// 展开时的宽（逻辑像素，夹在 `[ui.chat_width]` 范围里，最宽还受窗口宽 win_w 限：`layers::chat_max`）；收起是 None。版面只认这一个（`layers::board_area`、`chat_panel`）。
    pub fn side(&self, theme: &kb_theme::Theme, win_w: f32) -> Option<f32> {
        let r = &theme.ui.chat_width;
        (!self.folded).then(|| self.width.unwrap_or_else(|| crate::layers::chat_open(theme)).clamp(r.min, crate::layers::chat_max(theme, win_w)))
    }

    /// 白板页每帧告诉聊天栏此刻选中了什么、眼前是哪块白板；选中变了就让小片重新跟着选中走。
    /// 每帧都来：没变就只比一遍（不收集、不排序），变了才重排存下。
    pub fn set_board(&mut self, ids: &HashSet<Id>, here: Option<Id>) {
        if ids.len() != self.selection.len() || !self.selection.iter().all(|i| ids.contains(i)) {
            self.dismissed.clear();
            self.selection = ids.iter().copied().collect();
            self.selection.sort();
        }
        self.board = Some(BoardNow { here });
    }

    /// 选中里还没被去掉的（小片的候选；真画哪些见 `shown`）。不在白板页上就没有。
    pub fn chip_ids(&self) -> Vec<Id> {
        if self.board.is_none() {
            return Vec::new();
        }
        self.selection.iter().copied().filter(|i| !self.dismissed.contains(i)).collect()
    }

    /// 状态点是不是刚被点（取走）：点了就去设置页。
    pub fn take_settings(&mut self) -> bool {
        std::mem::take(&mut self.settings)
    }

    /// 取走拖宽累计的宽度变化（逻辑像素）。
    pub fn take_shift(&mut self) -> f32 {
        std::mem::take(&mut self.shift)
    }

    /// 切到这个会话（会话列表和搜索浮层共用）：丢掉在跑的一轮、收起列表，请求读它的消息。
    pub fn open_session(&mut self, s: Id) -> Request {
        self.drop_turn();
        self.unqueue();
        self.history = false;
        self.status = None;
        Request::Open(Some(s))
    }

    /// 每帧一次、排版之前：窗口刚变窄（或开机就窄）就把面板收起，白板整宽、内容居中；用户之后再展开不再被收回去。
    pub fn fit(&mut self, theme: &kb_theme::Theme, win: [f32; 2], dpr: f32) {
        let narrow = crate::layers::chat_auto_fold(theme, win, dpr);
        self.folded |= narrow && !self.narrow;
        self.narrow = narrow;
    }

    /// 展开聊天面板（搜索浮层里点了一个会话时用）。
    pub fn unfold(&mut self) {
        self.folded = false;
    }

    /// keep 命令的参数：选中的几轮（每轮开头的条目下标）各一问一答，去向 to。
    pub fn keep_args(&self, to: Keep, starts: &[usize]) -> serde_json::Value {
        serde_json::json!({ "to": to.word(), "turns": model::turns(&self.entries, starts) })
    }

    /// 第 i 条属于哪一轮：它前面（含它）最近的一句用户的话；开头没有用户的话的条目算第 0 轮。
    pub fn turn_of(&self, i: usize) -> usize {
        self.entries[..=i].iter().rposition(|e| matches!(e, Entry::User(_))).unwrap_or(0)
    }

    /// 开 / 关选取模式；关的时候清掉选中的，开的时候收起过去的对话。
    fn set_picking(&mut self, on: bool) {
        self.picking = on;
        self.picked.clear();
        if on {
            self.history = false;
        }
    }

    pub fn set_history(&mut self, on: bool) {
        self.history = on;
        if on {
            self.set_picking(false);
        }
    }

    /// 提议换了（命令线程回复）：白板的虚线框读 `proposals`，视图出数读 `pending`，两份一起换。
    pub fn set_proposals(&mut self, list: Vec<Proposed>) {
        self.pending.set(&list);
        self.proposals = list;
    }

    /// 命令线程的回复里属于聊天的那部分：外壳按种类分发到这里，不管此刻开着哪一页（聊天面板归外壳，window.rs）。
    /// 不是聊天的原样还回去给当前页面；`Opened` 两边都要（设置给白板），聊天只取自己的几样。
    pub fn reply(&mut self, mut r: Reply) -> Option<Reply> {
        match &mut r {
            Reply::Opened { session, messages, sessions, ai, proposals, settings, undone } => {
                self.reverted = undone.drain(..).collect();
                self.links.set(&settings.link);
                self.opened(session.take(), messages, std::mem::take(sessions), ai.clone());
                self.set_proposals(std::mem::take(proposals));
                return Some(r);
            }
            Reply::Sessions(..) | Reply::Proposals(_) | Reply::Turn { .. } | Reply::Ai(_) | Reply::Canvas { .. } | Reply::Component { .. } | Reply::AiChanged(_) | Reply::Organize(_) => {}
            _ => return Some(r),
        }
        match r {
            Reply::Sessions(list, proposals) => {
                self.reload = self.session.as_ref().is_some_and(|s| s.title == kb_domain::ORGANIZE_SESSION);
                self.sessions = list;
                self.set_proposals(proposals);
            }
            Reply::Proposals(list) => self.set_proposals(list),
            Reply::Turn { session, turn, canvas } => self.started(session, turn, canvas),
            Reply::Ai(info) => self.ai = info,
            Reply::Canvas { region, rev, snap } => self.previews.loaded(region, rev, snap),
            Reply::Component { id, rev, comp } => self.previews.loaded_card(id, rev, comp),
            Reply::AiChanged(c) => self.changed = c,
            Reply::Organize(e) => self.organize.event(e),
            _ => unreachable!("上面已经筛过"),
        }
        None
    }

    /// 当前会话里最近使用过的、仍在快照里的独立演示板。
    pub fn session_demo_board(&self, snap: &Snapshot) -> Option<Id> {
        self.entries
            .iter()
            .rev()
            .filter_map(|e| if let Entry::Demo { board, .. } = e { Some(*board) } else { None })
            .find(|&b| kb_domain::demo::frame(snap, b).is_some())
    }

    /// 每帧页面画之前外壳替聊天做的事（`window.rs` 调，和开着哪一页无关）：取走流式事件发给命令线程，预览取 `[space]`，
    /// 上一帧画出来缺的历史预览发请求。
    pub fn pump(&mut self, out: &mut crate::page::Outbox, space: kb_scene::space::Config) {
        // 白板页画的时候再交（`set_board`）；这一帧开的不是白板页就一直是空的。
        self.board = None;
        for r in self.poll() {
            out.send(r);
        }
        if std::mem::take(&mut self.reload) && let Some(s) = &self.session {
            out.send(Request::Open(Some(s.id)));
        }
        self.previews.poll();
        self.previews.set_space(space);
        for (region, rev) in self.previews.take_wanted() {
            out.send(Request::Canvas { region, rev });
        }
        for (id, rev) in self.previews.take_wanted_cards() {
            out.send(Request::Component { id, rev });
        }
    }

    pub fn opened(&mut self, session: Option<Session>, messages: &[Message], sessions: Vec<Session>, ai: Arc<AiInfo>) {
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
            // 排队的那句接在用户这会儿新打的草稿前面，不盖掉它。
            self.draft = if self.draft.is_empty() { text } else { format!("{text}
{}", self.draft) };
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
        // 选了"新演示白板"：AI 开出那块板后，目标就是这块板（片上写它的名字，下一条接着用它，不再另开）。
        if let (SessionEvent::DemoStep { board, .. }, kb_ai::Target::NewDemo) = (&ev, self.target) {
            self.target = kb_ai::Target::Board(*board);
        }
        let (ops, done) = model::apply(&mut self.entries, ev);
        if let Some(s) = done {
            self.status = Some(s);
            self.turn = None;
        }
        ops
    }

    /// 一帧：画聊天栏，跑 egui 输入框之前先把 kb-ui 的部分画完。art 给嵌入白板的画面；`proposals` 里没有的提议就是点过了。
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
        let latest = self.latest.clone();
        let chat_canvas = theme.ui_style("chat_canvas", &[]);
        let margin = chat_canvas.size[0] * dpr;
        let bottom = chat_canvas.padding * dpr;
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
        send
    }

    /// 收下 / 不要这几张待收卡：一次 batch（一次撤销），再让页面说一句带撤销的话。
    fn card_verdict(&self, nodes: &[Id], accept: bool) -> Vec<Intent> {
        let name = if accept { "accept_card" } else { "reject_card" };
        let commands: Vec<_> = nodes.iter().map(|n| serde_json::json!({ "name": name, "args": { "node": n } })).collect();
        let said = if accept { "已收下" } else { "已删除" };
        vec![Intent::Send(Request::act("batch", serde_json::json!({ "commands": commands }))), Intent::Said(said.into())]
    }

    /// 一帧的收尾（每个画聊天面板的页面各调一次）：`handle` 的结果里发请求的（Send、Keep）当场发给命令线程，
    /// 剩下的（Focus、Jump）是白板上的事，还给页面：白板页面自己做，别的页面让外壳切回白板（`Opens::Jump`、`Opens::Focus`）。
    pub fn finish(&mut self, ops: &mut crate::page::Outbox, out: &Output, send_key: bool, link_at: Rect, canvas_here: impl FnOnce() -> Option<Id>) -> Vec<Intent> {
        let mut board = Vec::new();
        for it in self.handle(out, send_key, link_at, canvas_here) {
            match it {
                Intent::Send(req) => _ = ops.send(req),
                Intent::Keep(to, starts) => _ = ops.send(Request::Keep(self.keep_args(to, &starts))),
                it => board.push(it),
            }
        }
        board
    }

    /// kb-ui 的事件 → 要做的事。link_at：被点的链接文字的位置（`UiState::link_at`）；canvas_here：新对话时的活跃区域（当前视口所在的区域），只在真发消息时才算。
    pub fn handle(&mut self, out: &Output, send_key: bool, link_at: Rect, canvas_here: impl FnOnce() -> Option<Id>) -> Vec<Intent> {
        let mut todo = Vec::new();
        let is = |e: &Event, name: &str| matches!(e, Event::Clicked(i) if *i == view::id(name));
        let mut send = send_key && self.turn.is_none();
        if std::mem::take(&mut self.width_done) {
            todo.extend(self.width.map(|w| Intent::Send(Request::ChatWidth(w))));
        }
        if self.picker.handle(&out.events, &mut self.target) {
            todo.push(Intent::OpenTarget(self.target));
        }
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
            } else if let Event::Clicked(c) = *e
                && let Some(k) = (0..self.shown.len()).find(|&k| c == view::id("chips").child(k).part("x"))
            {
                self.dismissed.insert(self.shown[k]);
            } else if is(e, "status") || crate::notice::Notice::settings_clicked(std::slice::from_ref(e)) {
                self.settings = true;
            } else if matches!(e, Event::Clicked(i) if *i == view::id("organize").part("stop")) {
                todo.push(Intent::Send(Request::OrganizeStop));
            } else if is(e, "organize") {
                if self.organize.click() {
                    todo.push(Intent::Send(Request::OrganizeNow));
                }
            } else if is(e, "mine") {
                if let Some(s) = model::system_session(&self.sessions).map(|s| s.id) {
                    todo.push(Intent::Send(self.open_session(s)));
                }
            } else if is(e, "pick") {
                self.set_picking(!self.picking);
            } else if is(e, "keep-board") || is(e, "keep-inbox") {
                let to = if is(e, "keep-board") { Keep::Board } else { Keep::Inbox };
                todo.push(Intent::Keep(to, self.picked.iter().copied().collect()));
                self.set_picking(false);
            } else if is(e, "history") {
                self.set_history(!self.history);
            } else if let Event::Picked(id, i) = *e {
                if id == view::id("organize") {
                    match self.organize.rows().into_iter().nth(i).and_then(|(_, go)| go) {
                        Some(organize::Go::Card(c)) => todo.push(Intent::Jump(c)),
                        Some(organize::Go::Log) => todo.extend(model::system_session(&self.sessions).map(|s| s.id).map(|s| Intent::Send(self.open_session(s)))),
                        None => {}
                    }
                    self.organize.close();
                } else if id == view::id("organize").part("away") {
                    self.organize.close();
                } else if id == view::id("list").part("link") {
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
                } else if id == view::id("sessions") {
                    // 列表是新的在上（不含系统会话）；点一个就打开它，面板收起。
                    if let Some(s) = model::user_sessions(&self.sessions).get(i).map(|s| s.id) {
                        todo.push(Intent::Send(self.open_session(s)));
                    }
                } else if id == view::id("list").part("now") {
                    // 预览卡角上的"当前"：切到最新版，再点切回。
                    if !self.latest.remove(&i) {
                        self.latest.insert(i);
                    }
                } else if id == view::id("list").part("undo") {
                    if let Some(Entry::Result { ops, .. }) = self.entries.get(i) {
                        // 撤没撤以操作日志为准：撤完重开会话读回来（`Reply::Opened::undone`）。
                        self.reload = true;
                        todo.push(Intent::Send(Request::Revert(ops.clone())));
                    }
                } else if let Some(Entry::Result { cards, .. }) = (0..self.entries.len()).find(|&n| id == view::id("list").child(n).part("row")).and_then(|n| self.entries.get(n)) {
                    todo.extend(cards.get(i).map(|&c| Intent::Jump(c)));
                } else if let (true, Some(Entry::Result { message, .. })) = (id == view::id("list"), self.entries.get(i)) {
                    if !self.result_open.remove(message) {
                        self.result_open.insert(*message);
                    }
                } else if let Some((n, verb)) = (0..self.entries.len()).find_map(|n| [("yes", true), ("no", false)].into_iter().find(|(p, _)| id == view::id("list").child(n).part(p)).map(|(_, v)| (n, v))) {
                    // 待收卡：一张，点哪张按哪张。
                    todo.extend(self.suggested.get(n).and_then(|v| v.get(i)).map(|&(node, _)| self.card_verdict(&[node], verb)).into_iter().flatten());
                } else if let Some(n) = (0..self.entries.len()).find(|&n| id == view::id("list").child(n).part("all")) {
                    let nodes: Vec<Id> = self.suggested.get(n).into_iter().flatten().filter(|(_, done)| !done).map(|(node, _)| *node).collect();
                    todo.extend(self.card_verdict(&nodes, true));
                } else if id == view::id("list").part("accept") {
                    if let Some(Entry::Proposal { message, index, .. }) = self.entries.get(i) {
                        todo.push(Intent::Send(Request::resolve((*message, *index), true)));
                    }
                } else if let (true, Some(Entry::Canvas { region, .. })) = (id == view::id("list"), self.entries.get(i)) {
                    todo.push(Intent::Focus(*region));
                } else if let (true, Some(Entry::Demo { board, .. })) = (id == view::id("list"), self.entries.get(i)) {
                    todo.push(Intent::Demo(*board));
                } else if let Some(Entry::Demo { board, steps, .. }) = (0..self.entries.len()).find(|&n| id == view::id("list").child(n).part("step")).and_then(|n| self.entries.get(n))
                    && let Some(step) = steps.get(i)
                {
                    todo.push(Intent::Step { board: *board, cards: step.cards.clone() });
                }
            }
        }
        if send && self.waiting.is_none() && !self.draft.trim().is_empty() {
            let text = std::mem::take(&mut self.draft).trim().to_string();
            let session = self.session.as_ref().map(|s| s.id);
            let canvas = session.and_then(|s| self.canvas.get(&s).copied()).or_else(canvas_here);
            // 这一次打开期间第一句话，或隔了一天：先插日期分隔（只看最近一条分隔，换天后日期文字不同）。
            let day = model::day_mark();
            if !self.entries.iter().rev().find_map(|e| if let Entry::Day(d) = e { Some(d) } else { None }).is_some_and(|d| *d == day) {
                self.entries.push(Entry::Day(day));
            }
            self.entries.push(Entry::User(text.clone()));
            // 附着的选中：小片的 id 随这句发出，发出后小片清空（选中还在白板上，下次变了再出）。
            let ids = std::mem::take(&mut self.shown);
            if !ids.is_empty() {
                self.entries.push(Entry::Picks(ids.clone()));
            }
            self.dismissed.extend(ids.iter().copied());
            // 目标白板每条都带，发出后照旧亮着（只有用户换或清才变）。
            let picks = kb_ai::Picks { ids, target: self.target };
            self.status = None;
            let say = Request::Say { session, canvas, text, picks };
            if self.ending.is_empty() {
                todo.push(Intent::Send(say));
            } else {
                self.waiting = Some(say);
            }
        }
        todo
    }
}
