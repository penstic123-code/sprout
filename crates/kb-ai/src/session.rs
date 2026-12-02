//! 会话循环：每一轮 = 系统提示 + 工具定义 + 消息（chat-ai.md）；活跃白板概要随用户那句话存进消息（board_context.rs）。
//! 模型要调工具就以 `actor = ai` 加会话 id 走命令层，结果回给模型，直到它不再调工具。
//! 消息在一轮说完时整条写入（一条消息一条操作日志记录）；流式的文字增量只走事件。
//!
//! 请求的前缀要逐字节稳定（design/tokens.md 第 1 节）：提示缓存按前缀命中；保留思考的签名绑定它前面的整段前缀，
//! 改了前面的任何东西，后面的思考块就失效，开了强制检查的账号直接 400
//! （依据：https://platform.claude.com/docs/en/about-claude/models/migration-guide 的 Opus 5.5 / Sonnet 5.5 各节，2026-11-25）。
//! 所以：system 每轮不重建；一轮里请求带哪些消息只在开头定一次（`Window`）；之后只往后追加。
//! 对话太长时在新一轮开始前压缩（compact.rs）：请求从最近一次摘要起，前缀只在压缩那一轮变一次。

use std::{
    path::Path,
    sync::{
        atomic::{AtomicBool, Ordering},
        mpsc::{self, Receiver},
        Arc,
    },
    thread,
};

use kb_command::{canvas_summary, decode, render, shorten_lines, tool_call, Ctx, Done, Engine, ToolOut, OVER_LIMIT};
use kb_domain::{Actor, Block, Id, Message, Role, Tokens, Usage};
use serde_json::{json, Value};

use crate::{
    board_context,
    compact, demo_step,
    event::{SessionEvent, Status},
    instant_suggest,
    local::{self, Local, LocalCli},
    picks::Picks,
    provider::{ModelError, ModelEvent, ModelProvider, Stop, ToolDef, TurnRequest},
    settings::{AiSettings, Settings, Task},
    tools,
};

/// 聊天的系统提示 = 聊天专用的几条 + 和外部工具（kb-mcp）共用的操作指南。
const SYSTEM_PROMPT: &str = concat!(include_str!("../../../assets/prompts/system.md"), include_str!("../../../assets/prompts/guide.md"));
/// 走本机 CLI（Claude Code / Codex）时多出来的一条。
const CLI_PROMPT: &str = include_str!("../../../assets/prompts/system-cli.md");
/// 成功后在聊天里插入组件卡的工具（工具名，组件 kind）：加一种组件就在这里加一行。
const COMPONENT_TOOLS: &[(&str, &str)] = &[("update_progress", kb_domain::progress::KIND), ("update_relation_board", kb_domain::relation_board::KIND)];

/// 一轮里谁来跑工具循环。
enum Backend {
    /// 我们自己跑：每次请求问一次模型接入。
    Api(Arc<dyn ModelProvider>),
    /// 本机 CLI 自己跑（local/）。
    Local(LocalCli),
}

pub struct Chat {
    pub(crate) engine: Arc<Engine>,
    backend: Backend,
    pub(crate) ai: AiSettings,
    tools: Vec<ToolDef>,
    pub(crate) system: String,
    /// 用量表里记的活的种类（design/tokens.md 第 7 节）：chat / hard / routine，和这个会话用的模型是同一种。
    task: Task,
    /// 请求只带 seq 大于它的消息：聊天是 0（全部），整理设成这次整理开始前的最后一条（只带当天的）。
    since: u64,
    /// 这一轮记下的"待确认"（`ai.hold` 里的工具不执行，只记在这里，由调用方写进摘要）。
    held: std::sync::Mutex<Vec<Block>>,
    /// 写压缩摘要的例行活模型；None = 不压缩（整理会话一轮很短，只带当天的消息，用不着）。
    compactor: Option<Arc<dyn ModelProvider>>,
    /// 执行工具时的 `Ctx::deny`：不交给模型的（tools_exclude）加上要确认的（hold）。
    /// 要确认的也禁，是因为夹在 batch 里会被直接执行、绕过确认；命令层每一步都查 deny，就退回给模型。
    pub(crate) deny: Vec<String>,
    /// 这一轮的目标白板和这一轮刚开、还没写进消息的演示板：同一次回复里的第二个 `demo_step` 接着用它（demo_step.rs）。每轮开头换新。
    demo: std::sync::Mutex<demo_step::Turn>,
}

/// 还在跑的轮（取消标记 + 线程）：程序退出时 `stop_turns` 靠它停并等，不让本机 CLI 和它的 kb-mcp 变孤儿。
static LIVE: std::sync::Mutex<Vec<(Arc<AtomicBool>, thread::JoinHandle<()>)>> = std::sync::Mutex::new(Vec::new());

/// 退出时的唯一收尾：立起所有在跑的轮的取消标记，最多等 `wait`，让各线程自己走完 `Running::drop`（杀掉 CLI 进程树，各平台一致）。
/// 超时没停下的不再等（进程马上退出）。
pub fn stop_turns(wait: std::time::Duration) {
    let turns = std::mem::take(&mut *LIVE.lock().unwrap_or_else(|e| e.into_inner()));
    for (cancel, _) in &turns {
        cancel.store(true, Ordering::Relaxed);
    }
    let end = std::time::Instant::now() + wait;
    for (_, h) in turns {
        while !h.is_finished() && std::time::Instant::now() < end {
            thread::sleep(std::time::Duration::from_millis(20));
        }
    }
}

/// 一轮对话在后台线程里跑；界面读 `events`，要停就调 `cancel`。
pub struct TurnHandle {
    pub events: Receiver<SessionEvent>,
    cancel: Arc<AtomicBool>,
}

impl TurnHandle {
    /// 只立起取消标记：后台线程在下一次醒来（cancel_poll_secs）就断开连接，照常按 `Action` → `Done(Cancelled)` 的顺序收尾。
    /// 不在这里抢发 Done：已经写进库的改动要靠随后的 `Action` 进撤销历史，所以想要它的调用方得把 `events` 读到 Done 为止。
    pub fn cancel(&self) {
        self.cancel.store(true, Ordering::Relaxed);
    }
}

impl Drop for TurnHandle {
    /// 没人再听这一轮了（关窗口）就停掉它：后台线程不再白白等网络、调工具。已经说完的一轮再"停"一次什么也不做。
    fn drop(&mut self) {
        self.cancel();
    }
}

/// 一次工具调用新建的卡：直接调的 `create`，或 `batch` 里名为 `create` 的步骤（结果和步骤一一对应）。`v` 是命令的原始结果。
fn created_ids(name: &str, input: &str, v: &Value) -> Vec<Id> {
    let input: Value = serde_json::from_str(input).unwrap_or_default();
    let id = |r: &Value| r["id"].as_str()?.parse::<Id>().ok();
    match name {
        "create" => id(&v).into_iter().collect(),
        "batch" => {
            let steps = input["commands"].as_array().into_iter().flatten();
            let results = v["results"].as_array().into_iter().flatten();
            steps.zip(results).filter(|(s, _)| s["name"] == "create").filter_map(|(_, r)| id(r)).collect()
        }
        _ => Vec::new(),
    }
}

/// 一轮请求带的消息，开头定一次，整轮不变：seq 大于 `from` 的原文（不含装摘要的消息）。
/// `summary` = 最近一次压缩的摘要块和装它的那条消息的 seq：摘要放在第一条原文最前面；
/// seq 小于它的原文是压缩时留下的，前缀变过，思考块全部去掉；之后产生的照常回传。
struct Window {
    from: u64,
    summary: Option<(Block, u64)>,
}

impl Window {
    /// 读会话现在的样子：`since` 之后，有压缩就从最近一次压缩点之后。
    fn of(all: &[Message], since: u64) -> Window {
        let last = all.iter().rev().take_while(|m| m.seq > since).find_map(|m| compact::summary(m).map(|(upto, text)| (m.seq, upto, text)));
        match last {
            Some((at, upto, text)) => Window { from: upto, summary: Some((Block::Compact { upto, text: text.into() }, at)) },
            None => Window { from: since, summary: None },
        }
    }

    /// 请求里带的原文（不含装摘要的消息）。
    fn raw<'a>(&self, all: &'a [Message]) -> impl Iterator<Item = &'a Message> {
        let from = self.from;
        all.iter().filter(move |m| m.seq > from && compact::summary(m).is_none())
    }

    /// 上一次的摘要文字（再压缩时和新折叠的原文合成一份）。
    fn summary_text(&self) -> Option<&str> {
        self.summary.as_ref().and_then(|(b, _)| if let Block::Compact { text, .. } = b { Some(text.as_str()) } else { None })
    }
}

/// 做成这个工具后要在聊天里插的组件卡。
pub(crate) fn component_card(name: &str, raw: &Value) -> Option<Block> {
    COMPONENT_TOOLS.iter().find(|(tool, _)| *tool == name).and_then(|(_, kind)| {
        Some(Block::ComponentRef { component_id: raw["component"].as_str()?.parse().ok()?, rev: raw["rev"].as_u64()?, kind: (*kind).into() })
    })
}

/// 插进回答里的嵌入块对应的事件。
pub(crate) fn component_event(block: Block) -> SessionEvent {
    match block {
        Block::ComponentRef { component_id, rev, kind } => SessionEvent::Component { component_id, rev, kind },
        Block::CanvasRef { canvas_id, rev } => SessionEvent::Canvas { canvas_id, rev },
        Block::DemoStep { board, title, cards, total } => SessionEvent::DemoStep { board, title, cards, total },
        _ => unreachable!("只有这三种嵌入块"),
    }
}

fn status_of(e: ModelError) -> Status {
    match e {
        ModelError::NoKey => Status::NoKey,
        ModelError::Auth => Status::BadKey,
        ModelError::Offline => Status::Offline,
        ModelError::Timeout => Status::Timeout,
        ModelError::Cancelled => Status::Cancelled,
        ModelError::Api(m) => Status::Failed(m),
    }
}

impl Chat {
    /// `compactor`：写压缩摘要的模型，用例行活那种任务造（design/tokens.md 第 5 节）。
    pub fn new(engine: Arc<Engine>, provider: Arc<dyn ModelProvider>, compactor: Arc<dyn ModelProvider>, settings: &Settings) -> Result<Chat, String> {
        Ok(Chat::with(engine, provider, settings.ai.clone(), SYSTEM_PROMPT, Task::Chat)?.compactor(compactor))
    }

    /// 走本机 CLI 的聊天（`vault` 是知识库文件夹，kb-mcp 按它找回本进程）。用的主人进程要开着本机管道（kb-bridge `serve`）。
    /// 对话由 CLI 自己续、自己压缩，所以这里不压缩。
    pub fn local(kind: Local, engine: Arc<Engine>, vault: &Path, settings: &Settings) -> Result<Chat, String> {
        let backend = Backend::Local(LocalCli::new(kind, vault, settings, Task::Chat, true)?);
        Chat::build(engine, backend, settings.ai.clone(), &format!("{SYSTEM_PROMPT}{CLI_PROMPT}"), Task::Chat)
    }

    /// 本机 CLI 版的 `with`（每日整理走本机 CLI 时用）：换系统提示、换工具排除表和上限，模型按 `task`；
    /// 每一轮都新开 CLI 会话，不续上一步或昨天的（整理每步的材料都在自己的开场白里）。
    pub fn local_with(kind: Local, engine: Arc<Engine>, vault: &Path, settings: &Settings, ai: AiSettings, system: &str, task: Task) -> Result<Chat, String> {
        Chat::build(engine, Backend::Local(LocalCli::new(kind, vault, settings, task, false)?), ai, system, task)
    }

    /// 换系统提示、换工具排除表和上限的会话（每日整理用）；其余循环完全一样。`task` 是用量表里的活的种类。
    pub fn with(engine: Arc<Engine>, provider: Arc<dyn ModelProvider>, ai: AiSettings, system: &str, task: Task) -> Result<Chat, String> {
        Chat::build(engine, Backend::Api(provider), ai, system, task)
    }

    fn build(engine: Arc<Engine>, backend: Backend, ai: AiSettings, system: &str, task: Task) -> Result<Chat, String> {
        let tools = tools::defs(&ai)?;
        let deny = ai.tools_exclude.iter().chain(&ai.hold).cloned().collect();
        Ok(Chat { engine, backend, ai, tools, system: system.into(), task, since: 0, held: Default::default(), compactor: None, deny, demo: Default::default() })
    }

    /// 用量表里记的活的种类。
    pub(crate) fn task(&self) -> Task {
        self.task
    }

    /// 具体的模型名（记进用量和 AI 提议的关系来源）。
    fn model(&self) -> &str {
        match &self.backend {
            Backend::Api(p) => p.model(),
            Backend::Local(c) => c.label(),
        }
    }

    /// 对话长了在新一轮开始前压缩，摘要由这个模型写（`with` 造的会话默认不压缩）。
    pub fn compactor(mut self, provider: Arc<dyn ModelProvider>) -> Chat {
        self.compactor = Some(provider);
        self
    }

    /// 请求只带 seq 大于 `seq` 的消息（整理会话天天续写，前几天的记录对今天没用）。
    pub fn since(mut self, seq: u64) -> Chat {
        self.since = seq;
        self
    }

    pub fn new_session(&self, title: &str) -> Result<Id, String> {
        let out = self.engine.exec("chat_session", json!({ "title": title }), &Ctx::new(Actor::User)).map_err(|e| e.to_string())?;
        out["id"].as_str().and_then(|s| s.parse().ok()).ok_or_else(|| "新会话没有 id".to_string())
    }

    /// wake：每发出一个事件后调用一次（界面借它醒来重画，不必一轮进行中每帧空转）；不需要就传 `Arc::new(|| {})`。
    pub fn start(self: &Arc<Self>, session: Id, canvas: Option<Id>, text: String, picks: Picks, wake: Arc<dyn Fn() + Send + Sync>) -> TurnHandle {
        let (tx, events) = mpsc::channel();
        let cancel = Arc::new(AtomicBool::new(false));
        let (chat, flag) = (self.clone(), cancel.clone());
        let worker = thread::spawn(move || {
            // 取消后也照发：最后的 Action（已写进库的改动）和 Done 都要送到；没人听时 send 失败，丢掉即可。
            let send = |e: SessionEvent| {
                let _ = tx.send(e);
                wake();
            };
            let status = chat.run_with(session, canvas, &text, &picks, &flag, &mut |e| send(e));
            send(SessionEvent::Done(status));
        });
        let mut live = LIVE.lock().unwrap_or_else(|e| e.into_inner());
        live.retain(|(_, h)| !h.is_finished());
        live.push((cancel.clone(), worker));
        TurnHandle { events, cancel }
    }

    /// 阻塞地跑完一轮对话（用户一句话 到 模型说完），返回结束状态。
    pub fn run(&self, session: Id, canvas: Option<Id>, text: &str, cancel: &AtomicBool, emit: &mut dyn FnMut(SessionEvent)) -> Status {
        self.run_with(session, canvas, text, &Picks::default(), cancel, emit)
    }

    /// 同 `run`，用户那句话还附着选中的东西 / 演示要求（`Picks`）。
    pub fn run_with(&self, session: Id, canvas: Option<Id>, text: &str, picks: &Picks, cancel: &AtomicBool, emit: &mut dyn FnMut(SessionEvent)) -> Status {
        self.turn(session, canvas, text, picks, cancel, emit).unwrap_or_else(Status::Failed)
    }

    /// 按顺序追加几条消息，一次操作（工具调用和结果要一起写，见 kb-command chat_append）。
    pub(crate) fn append(&self, session: Id, messages: &[(Role, &[Block])], actor: Actor) -> Result<(), String> {
        let ctx = Ctx { session: Some(session.to_string()), ..Ctx::new(actor) };
        let messages: Vec<Value> = messages.iter().map(|(role, blocks)| json!({ "role": role, "blocks": blocks })).collect();
        let args = json!({ "session": session, "messages": messages });
        self.engine.exec("chat_append", args, &ctx).map(|_| ()).map_err(|e| e.to_string())
    }

    /// 一次请求的用量记进用量表；丢了就丢了（ownership.md），不为它中断整轮。
    pub(crate) fn record(&self, session: Id, task: Task, model: &str, tokens: Tokens) {
        let usage = Usage { session, task: task.name().into(), model: model.into(), tokens };
        if let Err(e) = self.engine.store().add_usage(usage) {
            eprintln!("add_usage failed: {e}");
        }
    }

    /// 本轮请求带的消息：开头定一次，整轮工具循环不变。先看要不要压缩，再在用户那句话前面附上白板概要（有变化才附），写进会话。
    /// `since` = Some：模型那边只记得 seq 大于它的消息（本机 CLI 的续聊），概要按它算要发完整还是变化。
    fn open(&self, session: Id, canvas: Option<Id>, text: &str, picks: &Picks, since: Option<u64>, cancel: &AtomicBool) -> Result<Window, String> {
        let mut all = self.engine.store().messages(session).map_err(|e| e.to_string())?;
        if self.compact(session, &all, cancel)? {
            all = self.engine.store().messages(session).map_err(|e| e.to_string())?;
        }
        let w = since.map_or_else(|| Window::of(&all, self.since), |from| Window { from, summary: None });
        let sent: Vec<&str> = w.raw(&all).flat_map(|m| &m.blocks).filter_map(|b| if let Block::Context { text } = b { Some(text.as_str()) } else { None }).collect();
        let lines = shorten_lines(&canvas_summary(&self.engine.store().snapshot(), self.engine.settings(), canvas, self.engine.settings().summary.max_items), self.engine.store())?;
        // Picks 每条都带：目标白板那一句每条都要交给模型（选中的小片可以空）。
        let picked = picks.block(self.engine.store(), self.engine.settings())?;
        let blocks: Vec<Block> = board_context::context(&sent, &lines).map(|text| Block::Context { text }).into_iter().chain([Block::Text { text: text.into() }, picked]).collect();
        self.append(session, &[(Role::User, &blocks[..])], Actor::User)?;
        Ok(w)
    }

    /// 上一次请求的总输入超过 `[ai.compact] at_tokens` 就压缩：最近 `keep_turns` 轮之前的原文连同上一次的摘要，
    /// 交给例行活模型写成新摘要，追加一条消息。返回压了没有。摘要请求失败不拦这一轮：照旧带全部原文，下一轮再试。
    fn compact(&self, session: Id, all: &[Message], cancel: &AtomicBool) -> Result<bool, String> {
        let Some(provider) = &self.compactor else { return Ok(false) };
        let last = self.engine.store().last_usage(session, self.task.name()).map_err(|e| e.to_string())?;
        if last.is_none_or(|t| t.input + t.cache_write + t.cache_read <= self.ai.compact.at_tokens) {
            return Ok(false);
        }
        let w = Window::of(all, self.since);
        let raw: Vec<Message> = w.raw(all).cloned().collect();
        let Some(n) = compact::fold_count(&raw, self.ai.compact.keep_turns) else { return Ok(false) };
        let (block, used) = match compact::summarize(provider.as_ref(), w.summary_text(), &raw[..n], self.ai.compact.clip_chars, cancel) {
            Ok(r) => r,
            Err(e) => {
                eprintln!("压缩摘要失败：{e}");
                return Ok(false);
            }
        };
        if let Some(tokens) = used {
            self.record(session, Task::Routine, provider.model(), tokens);
        }
        let Some(block) = block else { return Ok(false) };
        self.append(session, &[(Role::Assistant, &[block][..])], Actor::Ai)?;
        Ok(true)
    }

    fn request(&self, session: Id, w: &Window) -> Result<TurnRequest, String> {
        let all = self.engine.store().messages(session).map_err(|e| e.to_string())?;
        let kept_before = w.summary.as_ref().map_or(0, |(_, at)| *at);
        let mut history: Vec<(Role, Vec<Block>)> = w
            .raw(&all)
            .map(|m| (m.role, m.blocks.iter().filter(|b| !(m.seq < kept_before && matches!(b, Block::Thinking { .. }))).cloned().collect()))
            .collect();
        // 摘要和第一条原文（一定是用户发话）合成一条用户消息：开头是用户消息，也不会有两条连着的同角色消息。
        if let Some((block, _)) = &w.summary {
            history[0].1.insert(0, block.clone());
        }
        Ok(TurnRequest { system: self.system.clone(), tools: self.tools.clone(), history })
    }

    fn turn(&self, session: Id, canvas: Option<Id>, text: &str, picks: &Picks, cancel: &AtomicBool, emit: &mut dyn FnMut(SessionEvent)) -> Result<Status, String> {
        // 这一轮里改了白板的操作：一轮说完作为"一次动作"交给界面，一键撤销（聊天消息本身不算）。
        let mut done_ops: Vec<String> = Vec::new();
        let mut created: Vec<Id> = Vec::new();
        let result = match &self.backend {
            Backend::Api(provider) => {
                let window = self.open(session, canvas, text, picks, None, cancel)?;
                *self.demo.lock().expect("演示板记录锁坏了") = demo_step::Turn { session, target: picks.target, board: None };
                self.turn_loop(provider.as_ref(), session, &window, cancel, emit, &mut done_ops, &mut created)
            }
            Backend::Local(cli) => {
                let history = self.engine.store().messages(session).map_err(|e| e.to_string())?;
                let resume = local::resume(&history, cli.kind).filter(|_| cli.resumable);
                let since = resume.as_ref().map_or_else(|| history.last().map_or(0, |m| m.seq), |r| r.1);
                self.open(session, canvas, text, picks, Some(since), cancel)?;
                let mut calls: Vec<Done> = Vec::new();
                let result = cli.turn(self, session, resume, since, cancel, emit, &mut calls);
                for c in calls {
                    done_ops.extend(c.raw["op"].as_str().map(String::from));
                    created.extend(created_ids(&c.name, &c.args.to_string(), &c.raw));
                }
                result
            }
        };
        // 新卡当场建议：和这一轮的其余操作同属一次动作（一键撤销连建议一起撤）；已取消的轮不做。
        if !cancel.load(Ordering::Relaxed) {
            let ctx = Ctx { session: Some(session.to_string()), model: Some(self.model().to_string()), ..Ctx::new(Actor::Ai) };
            done_ops.extend(instant_suggest::run(&self.engine, &ctx, &created, &self.ai));
        }
        if !done_ops.is_empty() {
            emit(SessionEvent::Action(done_ops));
        }
        result
    }

    #[allow(clippy::too_many_arguments)]
    fn turn_loop(&self, provider: &dyn ModelProvider, session: Id, window: &Window, cancel: &AtomicBool, emit: &mut dyn FnMut(SessionEvent), done_ops: &mut Vec<String>, created: &mut Vec<Id>) -> Result<Status, String> {
        let mut calls = 0;
        loop {
            let req = self.request(session, window)?;
            let mut blocks: Vec<Block> = Vec::new();
            let mut used: Option<Tokens> = None;
            let stopped = provider.stream(&req, cancel, &mut |ev| match ev {
                ModelEvent::Text(t) => {
                    emit(SessionEvent::Text(t.clone()));
                    match blocks.last_mut() {
                        Some(Block::Text { text }) => text.push_str(&t),
                        _ => blocks.push(Block::Text { text: t }),
                    }
                }
                ModelEvent::Block(b) => {
                    if let Block::ToolUse { id, name, input } = &b {
                        emit(SessionEvent::ToolCall { id: id.clone(), name: name.clone(), input: input.clone() });
                    }
                    blocks.push(b);
                }
                ModelEvent::Usage(t) => used = Some(t),
            });
            if let Some(tokens) = used {
                self.record(session, self.task, provider.model(), tokens);
            }
            let stop = match stopped {
                Ok(s) => s,
                Err(e) => {
                    // 没配上结果的工具调用不能留在历史里（模型接口会拒绝），出错时只留文字。
                    blocks.retain(|b| matches!(b, Block::Text { .. }));
                    if !blocks.is_empty() {
                        self.append(session, &[(Role::Assistant, &blocks[..])], Actor::Ai)?;
                    }
                    return Ok(status_of(e));
                }
            };
            if !blocks.iter().any(|b| matches!(b, Block::ToolUse { .. })) {
                if !blocks.is_empty() {
                    self.append(session, &[(Role::Assistant, &blocks[..])], Actor::Ai)?;
                }
                return Ok(match stop {
                    Stop::MaxTokens => Status::Truncated,
                    Stop::Refusal => Status::Refused,
                    _ => Status::Finished,
                });
            }

            let (mut shown, mut results) = (Vec::new(), Vec::new());
            for b in blocks {
                let Block::ToolUse { id, name, input } = &b else {
                    shown.push(b);
                    continue;
                };
                let run = if cancel.load(Ordering::Relaxed) {
                    Err("已取消".to_string())
                } else if calls >= self.ai.max_tool_calls {
                    Err(OVER_LIMIT.to_string())
                } else {
                    calls += 1;
                    self.call(session, name, input)
                };
                let (output, is_error, embedded) = match run {
                    Ok((out, raw, c, op)) => {
                        done_ops.extend(op);
                        created.extend(created_ids(name, input, &raw));
                        (out, false, c)
                    }
                    Err(m) => (m, true, None),
                };
                emit(SessionEvent::ToolResult { id: id.clone(), output: output.clone(), is_error });
                results.push(Block::ToolResult { id: id.clone(), output, is_error });
                shown.push(b.clone());
                // embed、demo_step、更新组件的工具：在这条工具调用的位置插入白板、步骤块或组件卡。
                if let Some(block) = embedded {
                    emit(component_event(block.clone()));
                    shown.push(block);
                }
            }
            self.append(session, &[(Role::Assistant, &shown[..]), (Role::User, &results[..])], Actor::Ai)?;
            if cancel.load(Ordering::Relaxed) {
                return Ok(Status::Cancelled);
            }
            if results.iter().any(|r| matches!(r, Block::ToolResult { output, .. } if output == OVER_LIMIT)) {
                return Ok(Status::ToolLimit);
            }
        }
    }

    /// 大改动先只 plan 一遍（参数和当前状态都对才记），记成"待确认"；同样的一条只记一次。
    fn hold(&self, name: &str, mut args: Value, ctx: &Ctx) -> Result<String, String> {
        decode(&self.engine.schema(name).map_err(|e| e.to_string())?, &mut args, self.engine.store())?;
        let out = self.engine.preview(name, args.clone(), ctx).map_err(|e| e.to_string())?;
        let label = out["summary"].as_str().unwrap_or(name).to_string();
        let block = Block::Proposal { tool: name.into(), input: args.to_string(), label: label.clone(), accepted: false, declined: false };
        let mut held = self.held.lock().expect("待确认表锁坏了");
        if !held.contains(&block) {
            held.push(block);
        }
        render(&json!({ "held": true, "summary": label }), self.engine.store(), &self.engine.settings().output)
    }

    /// 本机 CLI 那一轮里凭据记下的待确认并进来（和 `hold` 同样的块、同样只记一次）。
    pub(crate) fn hold_all(&self, calls: Vec<(String, Value, String)>) {
        let mut held = self.held.lock().expect("待确认表锁坏了");
        for (tool, args, label) in calls {
            let block = Block::Proposal { tool, input: args.to_string(), label, accepted: false, declined: false };
            if !held.contains(&block) {
                held.push(block);
            }
        }
    }

    /// 取走记下的"待确认"。
    pub fn take_held(&self) -> Vec<Block> {
        std::mem::take(&mut *self.held.lock().expect("待确认表锁坏了"))
    }

    /// 执行一个工具调用。成功返回（给模型的结果文字，命令的原始结果，embed 时的白板引用，写入时的操作 id）；失败返回给模型看的错误文字。
    /// 版本冲突和其他命令错误一样原样返回，模型重新读再改。
    fn call(&self, session: Id, name: &str, input: &str) -> Result<(String, Value, Option<Block>, Option<String>), String> {
        let mut args: Value = serde_json::from_str(input).map_err(|e| format!("参数不是合法 JSON：{e}"))?;
        if name == tools::EMBED {
            decode(&tools::embed_schema(), &mut args, self.engine.store())?;
            let snap = self.engine.store().snapshot();
            let want = args["canvas_id"].as_str().ok_or("缺少 canvas_id")?;
            let region = snap.region_named(want).ok_or_else(|| format!("找不到白板：{want}"))?;
            let raw = json!({ "canvas_id": region.id, "rev": snap.rev });
            let out = render(&raw, self.engine.store(), &self.engine.settings().output)?;
            return Ok((out, raw, Some(Block::CanvasRef { canvas_id: region.id, rev: snap.rev }), None));
        }
        // 能不能用由命令层判断（只归用户的标记 + deny），这里不另查名单。
        let ctx = |deny: &[String]| Ctx { session: Some(session.to_string()), model: Some(self.model().to_string()), deny: deny.to_vec(), ..Ctx::new(Actor::Ai) };
        if name == tools::DEMO_STEP {
            return demo_step::run(&self.engine, &ctx(&self.deny), args, &self.demo);
        }
        if self.ai.hold.iter().any(|h| h == name) {
            return self.hold(name, args, &ctx(&self.ai.tools_exclude)).map(|out| (out, Value::Null, None, None));
        }
        let ToolOut { raw: v, text } = tool_call(&self.engine, name, args, &ctx(&self.deny))?;
        let op = v["op"].as_str().map(String::from);
        let card = component_card(name, &v);
        Ok((text, v, card, op))
    }
}
