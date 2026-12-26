//! 聊天栏的状态和一帧的流程：取流式事件（不阻塞）→ kb-ui 画（view.rs）→ egui 输入框（input.rs）→ 点了什么变成请求。
//! 写入和读盘都发给命令线程（ops.rs），这里只持有界面要的东西。
//! 选取模式：每轮（一句用户的话 + 跟着的回答）可选，选好后"做成白板" / "放进收集盒"报成 `Intent::Keep`。

mod derived;
pub mod input;
pub mod links;
mod looking;
mod drag;
mod model;
pub mod organize;
pub mod preview;
pub mod target;
pub(crate) mod view;

use std::{
    collections::{BTreeSet, HashSet},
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
#[cfg(feature = "shots")]
pub use model::Suggestion;
pub use view::Fields;

#[derive(Default)]
pub struct ChatPane {
    /// 顶栏整理钮的状态和小面板。
    pub organize: organize::Organize,
    pub entries: Vec<Entry>,
    pub(crate) answer_drag: Option<drag::Answer>,
    pub(crate) suppress_keep: bool,
    /// 条目整体换掉（打开会话、新对话）时加一：kb-ui 的消息排版缓存按它和长度认消息，不逐帧哈希全文（chat_list.rs）。
    /// 同一 epoch 里条目只在末尾追加、最后一条只会变长（model::apply）。
    pub epoch: u64,
    /// 当前会话；None = 新对话（发第一句时才建）。
    pub session: Option<Session>,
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
    /// 拖放进左侧对话栏钉住的卡片（实例或节点 id）：跨页面常驻，直到用户点 × 或发送。
    pub pinned_cards: Vec<Id>,
    /// 用户在星芒片上钉住的目标白板（target.rs）：None = 跟着眼前那块（`target`）。一直钉着跨消息，直到用户换或按 ×。
    pub pinned: Option<kb_ai::Target>,
    /// 星芒片被点了、选白板的弹层还没开：弹层只在白板页上，白板页取走它打开（别的页先切回白板页），星芒片在哪一页都不是死钮。
    pub want_picker: bool,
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
    /// 眼前这块白板：位置栏最里面那个框，不在框里是 nav.rs `board_here`（开着的地图 / 单张，或视口中心落在的区域）。
    pub here: Option<Id>,
    /// 正看着一整张地图时的地图和视野中心（kb-command `Centre`）：没给坐标的卡放这附近。开着子白板时是 None。
    pub centre: Option<kb_command::Centre>,
}

/// 选中的几轮送到哪。
#[derive(Clone, Copy, Debug)]
pub enum Keep {
    Here,
    #[allow(dead_code)]
    Board,
    Inbox,
}

impl Keep {
    /// keep 命令的 to 参数。
    fn word(self) -> &'static str {
        match self {
            Keep::Here => "here",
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
    /// 在白板上打开这块板（步骤块的 board：演示板枢纽卡，或目标白板的区域 / 框实例；点了聊天里的演示条）。演示板和别的板一样开在白板上。
    Demo(Id),
    /// 演示条上点了一步：打开那块板、飞到这一步的卡（节点 id）、重放出场。
    Step { board: Id, cards: Vec<Id> },
    /// 白板上找到这张卡（预览面板的标题被点了）。
    Jump(Id),
    /// 查看待收的闪卡，不改变它的收取状态或白板视角。
    Preview(Id),
    /// 选取模式里选好的几轮（每轮开头的条目下标，从前到后）送去做成白板 / 放进收集盒。
    Keep(Keep, Vec<usize>),
}

impl ChatPane {
    /// 新窗口从收起状态开始，恢复最近会话不占用白板宽度。
    pub fn startup() -> Self {
        Self { folded: true, ..Self::default() }
    }

    /// 展开时的宽（逻辑像素，夹在 `[ui.chat_width]` 范围里，最宽还受窗口宽 win_w 限：`layers::chat_max`）；收起是 None。版面只认这一个（`layers::board_area`、`chat_panel`）。
    pub fn side(&self, theme: &kb_theme::Theme, win_w: f32) -> Option<f32> {
        (!self.folded).then(|| self.expanded_width(theme, win_w))
    }

    // 收起时白板立刻释放占位，聊天面板仍按展开宽度计算滑出的每一帧。
    pub(crate) fn expanded_width(&self, theme: &kb_theme::Theme, win_w: f32) -> f32 {
        self.width.unwrap_or_else(|| crate::layers::chat_open(theme))
            .clamp(theme.ui.chat_width.min, crate::layers::chat_max(theme, win_w))
    }

    /// 白板页每帧告诉聊天栏此刻选中了什么、眼前是哪块白板；选中变了就让小片重新跟着选中走。
    /// 每帧都来：没变就只比一遍（不收集、不排序），变了才重排存下。
    pub fn set_board(&mut self, ids: &HashSet<Id>, here: Option<Id>, centre: Option<kb_command::Centre>) {
        if ids.len() != self.selection.len() || !self.selection.iter().all(|i| ids.contains(i)) {
            self.dismissed.clear();
            self.selection = ids.iter().copied().collect();
            self.selection.sort();
        }
        self.board = Some(BoardNow { here, centre });
    }

    /// AI 这一条往哪写（星芒片，target.rs）：钉住的那块；没钉住就是眼前那块（白板页这一帧交的，别的页沿用刚才报过的那块，
    /// 和命令层的 `here` 同一块），从没看过白板是主白板。白板概要也写这一块（kb-ai picks.rs）。
    pub fn target(&self) -> kb_ai::Target {
        self.pinned.unwrap_or_else(|| self.board.map_or(self.viewed.here, |b| b.here).map_or(kb_ai::Target::Main, kb_ai::Target::Board))
    }

    /// 把白板卡片显式附着进对话栏：展开对话栏、收起历史和选取模式、聚焦输入框，并去重加入 `pinned_cards`。
    pub fn attach_cards(&mut self, ids: impl IntoIterator<Item = Id>) {
        self.folded = false;
        self.history = false;
        self.set_picking(false);
        self.focus_draft = true;
        for id in ids {
            self.dismissed.remove(&id);
            if !self.pinned_cards.contains(&id) {
                self.pinned_cards.push(id);
            }
        }
    }

    pub(crate) fn quote(&mut self, text: &str) {
        self.attach_cards([]);
        if !self.draft.is_empty() && !self.draft.ends_with('\n') { self.draft.push('\n'); }
        self.draft.push_str(text);
        self.draft.push('\n');
    }

    /// 拖入对话栏的片 + 白板当前选中里还没被去掉的（小片的候选；真画哪些见 `shown`）。
    pub fn chip_ids(&self, snap: &Snapshot) -> Vec<Id> {
        let mut out: Vec<Id> = self.pinned_cards.iter().copied().filter(|i| !self.dismissed.contains(i)).collect();
        if self.board.is_some() {
            for &i in &self.selection {
                // 拖入是节点，框选是实例。已固定或点掉同一张卡时，不重复显示，也不把正文带给模型两遍。
                if snap.instance(i).is_some_and(|inst| out.contains(&inst.node) || self.dismissed.contains(&inst.node)) {
                    continue;
                }
                if !self.dismissed.contains(&i) && !out.contains(&i) {
                    out.push(i);
                }
            }
        }
        out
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

    /// 阅读页「按摘录出卡」：展开聊天栏、退出选取和历史面板；空闲时立刻发送，正忙时排入等待队列，已有排队时给出提示。
    pub fn ask_with_cards(&mut self, text: String, ids: Vec<Id>, out: &mut crate::page::Outbox) {
        self.folded = false;
        self.history = false;
        self.set_picking(false);
        if self.waiting.is_some() {
            self.entries.push(Entry::Faint("对话正忙，请等上一条消息发送后再试".into()));
            return;
        }
        let mut todo = Vec::new();
        self.push_say(text, ids, &mut todo);
        for it in todo {
            if let Intent::Send(req) = it {
                _ = out.send(req);
            }
        }
    }

    /// keep 命令的参数：选中的几轮（每轮开头的条目下标）各一问一答，去向 to；带上当前会话 id 供写入来源属性。
    pub fn keep_args(&self, to: Keep, starts: &[usize]) -> serde_json::Value {
        let mut args = serde_json::json!({ "to": to.word(), "turns": model::turns(&self.entries, starts) });
        if let Some(s) = &self.session {
            args["session"] = serde_json::json!(s.id.to_string());
        }
        args
    }

    /// 把一条用户消息送入当前会话（日期分隔 + 气泡 + 可选选中片 + `Request::Say`），正常发话和「提炼」共用。
    fn push_say(&mut self, text: String, ids: Vec<Id>, todo: &mut Vec<Intent>) {
        let session = self.session.as_ref().map(|s| s.id);
        // 这一次打开期间第一句话，或隔了一天：先插日期分隔（只看最近一条分隔，换天后日期文字不同）。
        let day = model::day_mark();
        if !self.entries.iter().rev().find_map(|e| if let Entry::Day(d) = e { Some(d) } else { None }).is_some_and(|d| *d == day) {
            self.entries.push(Entry::Day(day));
        }
        self.entries.push(Entry::User(text.clone()));
        if !ids.is_empty() {
            self.entries.push(Entry::Picks(ids.clone()));
        }
        self.dismissed.extend(ids.iter().copied());
        self.pinned_cards.retain(|id| !ids.contains(id));
        // 目标白板每条都带（钉住的，或此刻眼前那块），发出后钉住的照旧钉着（只有用户换或按 × 才变）。
        let picks = kb_ai::Picks { ids, target: Some(self.target()) };
        self.status = None;
        let say = Request::Say { session, text, picks };
        if self.turn.is_none() && self.ending.is_empty() {
            todo.push(Intent::Send(say));
        } else {
            self.waiting = Some(say);
        }
    }

    /// 第 i 条属于哪一轮：它前面（含它）最近的一句用户的话；开头没有用户的话的条目算第 0 轮。
    pub fn turn_of(&self, i: usize) -> usize {
        self.entries[..=i].iter().rposition(|e| matches!(e, Entry::User(_))).unwrap_or(0)
    }

    /// 开 / 关选取模式；关的时候清掉选中的，开的时候收起过去的对话（系统整理会话或无用户轮次时不开）。
    fn set_picking(&mut self, on: bool) {
        self.picking = on && model::can_pick(self.session.as_ref(), &self.entries);
        self.picked.clear();
        if self.picking {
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
            Reply::Sessions(..) | Reply::Proposals(_) | Reply::Turn { .. } | Reply::LongIds(_) | Reply::Ai(_) | Reply::Canvas { .. } | Reply::Component { .. } | Reply::AiChanged(_) | Reply::Organize(_) => {}
            _ => return Some(r),
        }
        match r {
            Reply::Sessions(list, proposals) => {
                self.reload = self.session.as_ref().is_some_and(|s| s.title == kb_domain::ORGANIZE_SESSION);
                self.sessions = list;
                self.set_proposals(proposals);
            }
            Reply::Proposals(list) => self.set_proposals(list),
            Reply::Turn { session, turn } => self.started(session, turn),
            Reply::LongIds(found) => {
                self.links.found(found);
                self.derived = None;
            }
            Reply::Ai(info) => self.ai = info,
            Reply::Canvas { region, rev, snap } => self.previews.loaded(region, rev, snap),
            Reply::Component { id, rev, comp } => self.previews.loaded_card(id, rev, comp),
            Reply::AiChanged(c) => self.changed = c,
            Reply::Organize(e) => self.organize.event(e),
            _ => unreachable!("上面已经筛过"),
        }
        None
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
        // 回话里 `[[#n]]` 还不知道是哪张卡的编号：问命令线程换成长 id（links.rs）。
        if let Some(ns) = self.links.take_wanted() {
            out.send(Request::LongIds(ns));
        }
    }

    pub fn opened(&mut self, session: Option<Session>, messages: &[Message], sessions: Vec<Session>, ai: Arc<AiInfo>) {
        self.sessions = sessions;
        self.entries = model::from_messages(messages);
        self.epoch += 1;
        self.links.forget();
        self.latest.clear();
        self.session = session;
        self.ai = ai;
        self.set_picking(false);
    }

    /// 一轮开始：新会话的标题在这时记下。
    pub fn started(&mut self, session: Session, turn: TurnHandle) {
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
        if let Some(turn) = &self.turn {
            let events: Vec<SessionEvent> = turn.events.try_iter().collect();
            for ev in events {
                out.extend(self.apply(ev).map(Request::Record));
            }
        }
        if self.turn.is_none() && self.ending.is_empty() {
            out.extend(self.waiting.take());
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
        // 选了"新演示白板"：AI 开出那块板后，钉住的目标就是这块板（片上写它的名字，下一条接着用它，不再另开）。
        if let (SessionEvent::DemoStep { board, .. }, Some(kb_ai::Target::NewDemo)) = (&ev, self.pinned) {
            self.pinned = Some(kb_ai::Target::Board(*board));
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
        // 钉住的白板已经没了（删了、保留后换了身份）：回到跟随，片上不留一块不存在的板。
        if let Some(kb_ai::Target::Board(b)) = self.pinned && kb_domain::board::space(snap, b).is_none() {
            self.pinned = None;
        }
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


    /// 一帧的收尾（每个画聊天面板的页面各调一次）：`handle` 的结果里发请求的（Send、Keep）当场发给命令线程，
    /// 剩下的（Focus、Jump）是白板上的事，还给页面：白板页面自己做，别的页面让外壳切回白板（`Opens::Jump`、`Opens::Focus`）。
    pub fn finish(&mut self, ops: &mut crate::page::Outbox, out: &Output, send_key: bool, link_at: Rect) -> Vec<Intent> {
        let mut board = Vec::new();
        for it in self.handle(out, send_key, link_at) {
            match it {
                Intent::Send(req) => _ = ops.send(req),
                Intent::Keep(to, starts) => _ = ops.send(Request::Keep(self.keep_args(to, &starts))),
                it => board.push(it),
            }
        }
        board
    }

    /// kb-ui 的事件 → 要做的事。link_at：被点的链接文字的位置（`UiState::link_at`）。
    pub fn handle(&mut self, out: &Output, send_key: bool, link_at: Rect) -> Vec<Intent> {
        let mut todo = Vec::new();
        let is = |e: &Event, name: &str| matches!(e, Event::Clicked(i) if *i == view::id(name));
        let mut send = send_key && self.turn.is_none();
        if std::mem::take(&mut self.width_done) {
            todo.extend(self.width.map(|w| Intent::Send(Request::ChatWidth(w))));
        }
        self.want_picker |= target::clicked(&out.events, &mut self.pinned);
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
                let removed = self.shown[k];
                self.dismissed.insert(removed);
                self.pinned_cards.retain(|&id| id != removed);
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
            } else if is(e, "keep-here") || is(e, "keep-inbox") {
                let starts: Vec<usize> = self.picked.iter().copied().collect();
                if !model::turn_pairs(&self.entries, &starts).is_empty() {
                    let to = if is(e, "keep-here") { Keep::Here } else { Keep::Inbox };
                    todo.push(Intent::Keep(to, starts));
                }
                self.set_picking(false);
            } else if is(e, "distill-board") {
                if self.turn.is_none() && self.waiting.is_none() && !self.picked.is_empty() {
                    let starts: Vec<usize> = self.picked.iter().copied().collect();
                    let pairs = model::turn_pairs(&self.entries, &starts);
                    if !pairs.is_empty() {
                        let text = distill_prompt(&pairs);
                        self.set_picking(false);
                        self.push_say(text, Vec::new(), &mut todo);
                    }
                }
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
                    // `[[#n]]` 写的卡直接跳过去；标题自动链接先出预览（点预览的标题再跳）。
                    match self.links.named(i as u32) {
                        Some(node) => todo.push(Intent::Jump(node)),
                        None => self.links.open(i as u32, link_at),
                    }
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
                } else if id == view::id("list").part("keep") {
                    if !self.suppress_keep && let Some(args) = self.answer_args(i) {
                        todo.push(Intent::Send(Request::Keep(args)));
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
                } else if let Some(n) = (0..self.entries.len()).find(|&n| id == view::id("list").child(n).part("open")) {
                    todo.extend(self.suggested.get(n).and_then(|v| v.get(i)).map(|&(node, _)| Intent::Preview(node)));
                } else if let Some((n, verb)) = (0..self.entries.len()).find_map(|n| [("yes", true), ("no", false)].into_iter().find(|(p, _)| id == view::id("list").child(n).part(p)).map(|(_, v)| (n, v))) {
                    // 待收卡：一张，点哪张按哪张。
                    if let Some(&(node, false)) = self.suggested.get(n).and_then(|v| v.get(i)) {
                        todo.push(Intent::Send(Request::DecideCards { nodes: vec![node], accept: verb }));
                    }
                } else if let Some(n) = (0..self.entries.len()).find(|&n| id == view::id("list").child(n).part("all")) {
                    let nodes: Vec<Id> = self.suggested.get(n).into_iter().flatten().filter(|(_, done)| !done).map(|(node, _)| *node).collect();
                    if !nodes.is_empty() {
                        todo.push(Intent::Send(Request::DecideCards { nodes, accept: true }));
                    }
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
            let ids = std::mem::take(&mut self.shown);
            self.push_say(text, ids, &mut todo);
        }
        todo
    }
}

fn clip_chars(s: &str, max: usize) -> String {
    let mut out: String = s.chars().take(max).collect();
    if s.chars().count() > max {
        out.push('…');
    }
    out
}

/// 拼「提炼」消息：把选中轮次的问与答原文附进提示，避免长对话压缩后丢失旧轮次内容。
fn distill_prompt(pairs: &[(String, String)]) -> String {
    let mut out = format!("把选中的这 {} 轮对话提炼成核心要点卡片，按合适的结构用 compose 排到当前白板上：", pairs.len());
    for (k, (ask, answer)) in pairs.iter().enumerate() {
        let ask = clip_chars(ask.trim(), 600);
        let ans = clip_chars(answer.trim(), 1500);
        out.push_str(&format!("\n\n【第 {} 轮】\n问：{ask}", k + 1));
        if !ans.is_empty() {
            out.push_str(&format!("\n答：{ans}"));
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use kb_ui::Output;

    fn pane_with_turn() -> ChatPane {
        ChatPane {
            session: Some(Session { id: Id(42), title: "测试会话".into() }),
            entries: vec![Entry::User("第一问".into()), Entry::Ai("第一答".into())],
            ..ChatPane::default()
        }
    }

    fn out_with(events: Vec<Event>) -> Output {
        Output { list: kb_scene::DrawList { background: [0.0; 4], items: Vec::new() }, events, animating: false, cursor: Default::default(), cursor_held: false, escape: false }
    }

    #[test]
    fn suggestions_use_tool_ids_across_rename_reload_and_out_of_order_results() {
        use kb_domain::{Block, Node, Role, Snapshot, Status, deck::{self, Mark}};
        let mut pane = pane_with_turn();
        let mut snap = Snapshot::default();
        let (a, b) = (Id(10), Id(11));
        for id in [a, b] {
            snap.nodes.insert(id, Node { id, kind: "note".into(), status: Status::Confirmed, title: "同一道题".into(), body: id.to_string(), aliases: vec![] });
            snap.props.insert(id, vec![(deck::MARK.into(), Mark::Suggested.raw())]);
        }
        let mut calls = vec![];
        let mut results = vec![];
        for id in ["first", "second", "failed"] {
            let name = "propose_card".to_string();
            let input = serde_json::json!({"question": "同一道题"}).to_string();
            pane.apply(SessionEvent::ToolCall { id: id.into(), name: name.clone(), input: input.clone() });
            calls.push(Block::ToolUse { id: id.into(), name, input });
        }
        for (id, output, is_error) in [("second", "id: #2", false), ("failed", "id: #1", true), ("first", "id: #1", false)] {
            pane.apply(SessionEvent::ToolResult { id: id.into(), output: output.into(), is_error });
            results.push(Block::ToolResult { id: id.into(), output: output.into(), is_error });
        }
        let message = |seq, role, blocks| Message { id: Id(seq as u128), session: Id(42), seq, role, blocks };
        let history = model::from_messages(&[message(1, Role::Assistant, calls), message(2, Role::User, results)]);
        assert_eq!(&pane.entries[2..], &history);
        let Entry::Suggest(items) = &history[0] else { panic!("出卡没有合并") };
        assert!(model::suggest_rows(items, &mut pane.links, &snap).is_empty());
        assert_eq!(pane.links.take_wanted(), Some(vec![1, 2]));
        pane.links.found(vec![(1, Some(a)), (2, Some(b))]);
        assert_eq!(model::suggest_rows(items, &mut pane.links, &snap), vec![(a, false), (b, false)]);
        snap.nodes.get_mut(&a).unwrap().title = "改过的题目".into();
        snap.props.insert(a, vec![(deck::MARK.into(), Mark::Card.raw())]);
        pane.entries = history.clone();
        pane.suggested = vec![model::suggest_rows(items, &mut pane.links, &snap)];
        let row = view::id("list").child(0);
        let open = pane.handle(&out_with(vec![Event::Picked(row.part("open"), 0)]), false, [0.0; 4]);
        assert!(matches!(open.as_slice(), [Intent::Preview(id)] if *id == a));
        let all = pane.handle(&out_with(vec![Event::Picked(row.part("all"), 0)]), false, [0.0; 4]);
        assert!(matches!(all.as_slice(), [Intent::Send(Request::DecideCards { nodes, accept: true })] if nodes == &[b]));
        snap.nodes.remove(&b);
        assert_eq!(model::suggest_rows(items, &mut pane.links, &snap), vec![(a, true)]);
    }

    #[test]
    fn drag_answer_keeps_session_and_question_without_sending_or_double_click() {
        use crate::cross_drop::Target;
        use kb_ui::Input;
        let mut pane = pane_with_turn();
        let theme = kb_theme::load(&[]).unwrap();
        let list = view::id("list");
        let grab = Event::Picked(list.part("lift_answer"), 1);
        let press = Input { pointer: Some([10.,100.]), down: true, pressed: true, ..Default::default() };
        let release = Input { pointer: Some([540.,20.]), released: true, ..Default::default() };
        assert!(pane.answer_drop(&[grab], &press).is_none());
        assert!(pane.carry_answer(&release, &theme, 1.5));
        let (answer, _) = pane.answer_drop(&[], &release).unwrap();
        let Some(Request::Keep(args)) = answer.request(Target::Flash, None) else { panic!("应当制卡") };
        assert_eq!(args["session"], Id(42).to_string());
        assert_eq!(args["turns"][0]["answer"], "第一答");
        assert_eq!(args["turns"][0]["title"], "第一问");
        assert_eq!(args["flashcard"], true);
        assert!(pane.handle(&out_with(vec![Event::Picked(list.part("keep"), 1)]), false, [0.;4]).is_empty());
        assert!(!pane.carry_answer(&Input::default(), &theme, 1.));
        pane.answer_drop(&[Event::Picked(list.part("lift_answer"), 1)], &press);
        assert!(!pane.carry_answer(&Input::default(), &theme, 1.));
        assert!(pane.answer_drop(&[], &release).is_none(), "失焦后不能补发保存");
    }

    #[test]
    fn single_ai_keep_emits_here_request_with_session() {
        let mut pane = pane_with_turn();
        let intents = pane.handle(&out_with(vec![Event::Picked(view::id("list").part("keep"), 1)]), false, [0.0; 4]);
        assert_eq!(intents.len(), 1, "保存成功前不应给出成功提示");
        let Intent::Send(Request::Keep(args)) = &intents[0] else { panic!("expected Keep request") };
        assert_eq!(args["to"], "here");
        assert_eq!(args["session"], Id(42).to_string());
        assert_eq!(args["turns"][0]["ask"], "");
        assert_eq!(args["turns"][0]["answer"], "第一答");
    }

    #[test]
    fn pick_bar_keep_here_and_distill_work() {
        let mut pane = pane_with_turn();
        pane.picking = true;
        pane.picked.insert(0);
        let args = pane.keep_args(Keep::Here, &[0]);
        assert_eq!(args["to"], "here");
        assert_eq!(args["session"], Id(42).to_string());
        assert_eq!(args["turns"][0]["ask"], "第一问");
        assert_eq!(args["turns"][0]["answer"], "第一答");

        let intents = pane.handle(&out_with(vec![Event::Clicked(view::id("distill-board"))]), false, [0.0; 4]);
        assert!(!pane.picking);
        assert_eq!(intents.len(), 1);
        let Intent::Send(Request::Say { session, text, picks }) = &intents[0] else { panic!("expected Say") };
        assert_eq!(*session, Some(Id(42)));
        assert!(text.contains("compose"));
        assert!(text.contains("第一问"));
        assert!(text.contains("第一答"));
        assert!(picks.ids.is_empty());
        assert!(picks.target.is_some());
    }

    #[test]
    fn organize_session_cannot_pick_and_compose_renders_card_entries() {
        let mut pane = ChatPane {
            session: Some(Session { id: Id(7), title: kb_domain::ORGANIZE_SESSION.into() }),
            entries: vec![Entry::Ai("整理结果".into())],
            ..ChatPane::default()
        };
        pane.handle(&out_with(vec![Event::Clicked(view::id("pick"))]), false, [0.0; 4]);
        assert!(!pane.picking);

        let mut entries = Vec::new();
        model::apply(
            &mut entries,
            SessionEvent::ToolCall {
                id: "t1".into(),
                name: "compose".into(),
                input: r##"{"cards":[{"title":"卡一"},{"node":"#1"},{"title":"卡二"}]}"##.into(),
            },
        );
        let card_briefs: Vec<_> = entries
            .iter()
            .filter_map(|e| match e {
                Entry::Tool { name, brief } if model::is_card_tool(name, brief.as_deref()) => brief.clone(),
                _ => None,
            })
            .collect();
        assert_eq!(card_briefs, vec!["卡一".to_string(), "卡二".to_string()]);
    }

    #[test]
    fn ask_with_cards_queues_when_busy_and_flushes_after_done() {
        let mut pane = pane_with_turn();
        let (_tx, events) = std::sync::mpsc::channel();
        pane.turn = Some(TurnHandle::for_test(events));

        let mut out = crate::page::Outbox::new(None);
        pane.ask_with_cards("按摘录出卡".into(), vec![Id(12)], &mut out);
        assert!(pane.waiting.is_some(), "正忙时应排入 waiting");
        assert!(pane.poll().is_empty(), "上一轮未结束前不得提前发出 waiting");

        // 已有 waiting 时再次调用应给出可见状态提示而不静默丢弃。
        pane.ask_with_cards("再来一条".into(), vec![Id(13)], &mut out);
        assert!(matches!(pane.entries.last(), Some(Entry::Faint(_))));

        // 上一轮完成后，poll 放行 waiting。
        pane.apply(SessionEvent::Done(Status::Finished));
        let flushed = pane.poll();
        assert!(matches!(flushed.as_slice(), [Request::Say { text, .. }] if text == "按摘录出卡"));
    }

    #[test]
    fn ask_with_cards_unfolds_exits_pick_and_records_user_say() {
        let mut pane = pane_with_turn();
        pane.folded = true;
        pane.history = true;
        pane.picking = true;
        pane.picked.insert(0);

        let mut out = crate::page::Outbox::new(None);
        pane.ask_with_cards("按摘录出卡".into(), vec![Id(12), Id(13)], &mut out);

        assert!(!pane.folded);
        assert!(!pane.history);
        assert!(!pane.picking);
        assert!(pane.picked.is_empty());
        assert!(pane.entries.iter().any(|e| matches!(e, Entry::User(s) if s == "按摘录出卡")));
        assert!(pane.entries.iter().any(|e| matches!(e, Entry::Picks(ids) if ids == &[Id(12), Id(13)])));
    }

    #[test]
    fn startup_stays_folded_after_session_restore_and_allows_manual_open() {
        let theme = kb_theme::load(&[]).unwrap();
        for width in [800., 1920.] {
            let mut pane = ChatPane::startup();
            pane.fit(&theme, [width, 800.], 1.);
            pane.opened(None, &[], Vec::new(), Default::default());
            assert!(pane.side(&theme, width).is_none());
            pane.unfold();
            pane.fit(&theme, [width, 800.], 1.);
            assert!(pane.side(&theme, width).is_some());
        }
    }

    #[test]
    fn quote_keeps_the_existing_draft_and_never_sends() {
        let mut pane = ChatPane { folded: true, history: true, draft: "这段的出处".into(), ..Default::default() };
        pane.attach_cards([Id(1)]);
        pane.quote("《示例》\n高亮内容");
        assert_eq!(pane.draft, "这段的出处\n《示例》\n高亮内容\n");
        assert_eq!(pane.chip_ids(&Snapshot::default()), vec![Id(1)]);
        assert!(!pane.folded && pane.focus_draft && pane.waiting.is_none());
    }

    #[test]
    fn a_dragged_card_does_not_repeat_its_selected_instance_after_dismissal() {
        let mut pane = ChatPane::default();
        let mut snap = Snapshot::default();
        snap.instances.push(kb_domain::Instance { id: Id(20), node: Id(10), region: Id(1), parent: None, pos: [0.0; 2], size: None, style: None, pad: None, z: None });
        pane.set_board(&HashSet::from([Id(20)]), None, None);
        assert_eq!(pane.chip_ids(&snap), vec![Id(20)]);
        pane.attach_cards([Id(10)]);
        pane.shown = pane.chip_ids(&snap);
        assert_eq!(pane.shown, vec![Id(10)]);
        pane.handle(&out_with(vec![Event::Clicked(view::id("chips").child(0).part("x"))]), false, [0.0; 4]);
        assert!(pane.chip_ids(&snap).is_empty());
        pane.attach_cards([Id(10)]);
        assert_eq!(pane.chip_ids(&snap), vec![Id(10)]);
    }

    #[test]
    fn attach_cards_pins_across_pages_and_clears_on_dismiss_or_send() {
        let mut pane = ChatPane { folded: true, history: true, picking: true, ..ChatPane::default() };
        pane.attach_cards([Id(10), Id(20), Id(10)]);
        assert!(!pane.folded && !pane.history && !pane.picking && pane.focus_draft);
        assert_eq!(pane.chip_ids(&Snapshot::default()), vec![Id(10), Id(20)]);

        pane.shown = vec![Id(10), Id(20)];
        pane.handle(&out_with(vec![Event::Clicked(view::id("chips").child(0).part("x"))]), false, [0.0; 4]);
        assert_eq!(pane.chip_ids(&Snapshot::default()), vec![Id(20)]);

        pane.shown = vec![Id(20)];
        pane.draft = "解释这张卡".into();
        let intents = pane.handle(&out_with(vec![Event::Clicked(view::id("send"))]), false, [0.0; 4]);
        assert_eq!(intents.len(), 1);
        assert!(pane.pinned_cards.is_empty());
        assert!(pane.chip_ids(&Snapshot::default()).is_empty());
    }
}
