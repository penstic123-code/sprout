//! 会话循环：每一轮 = 系统提示 + 工具定义 + 消息（chat-ai.md）；活跃白板概要随用户那句话存进消息（board_context.rs）。
//! 模型要调工具就以 `actor = ai` 加会话 id 走命令层，结果回给模型，直到它不再调工具。
//! 消息在一轮说完时整条写入（一条消息一条操作日志记录）；流式的文字增量只走事件。
//!
//! 请求的前缀要逐字节稳定（design/tokens.md 第 1 节）：提示缓存按前缀命中；保留思考的签名绑定它前面的整段前缀，
//! 改了前面的任何东西，后面的思考块就失效，开了强制检查的账号直接 400
//! （依据：https://platform.claude.com/docs/en/about-claude/models/migration-guide 的 Opus 5.5 / Sonnet 5.5 各节，2026-11-25）。
//! 所以：system 每轮不重建；一轮里请求带哪些消息只在开头定一次（`Window`）；之后只往后追加。
//! 对话太长时在新一轮开始前压缩（compact.rs）：请求从最近一次摘要起，前缀只在压缩那一轮变一次。
//! 在跑的轮和退出收尾在 session/turns.rs，一轮请求带哪些消息和压缩在 session/window.rs。

use std::{
    path::Path,
    sync::{
        atomic::{AtomicBool, Ordering},
        mpsc, Arc,
    },
    thread,
};

mod turns;
mod window;
pub use turns::{stop_turns, TurnHandle};
use window::Window;

use kb_command::{decode, render, tool_call, Ctx, Engine, ToolOut, OVER_LIMIT};
use kb_domain::{Actor, Block, Id, Message, Role, Tokens, Usage};
use serde_json::{json, Value};

use crate::{
    demo_step,
    event::{SessionEvent, Status},
    instant_suggest,
    local::{self, Local, LocalCli},
    picks::Picks,
    provider::{ModelError, ModelEvent, ModelProvider, Stop, ToolDef},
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

/// 一次工具调用新建的卡：直接调的 `create` / `compose`，或 `batch` 里名为 `create` / `compose` 的步骤（结果和步骤一一对应）。`v` 是命令的原始结果。
fn created_ids(name: &str, input: &str, v: &Value) -> Vec<Id> {
    let input: Value = serde_json::from_str(input).unwrap_or_default();
    let id = |r: &Value| r["id"].as_str()?.parse::<Id>().ok();
    let cards = |r: &Value| -> Vec<Id> {
        r["cards"].as_array().into_iter().flatten().filter_map(|x| x.as_str()?.parse::<Id>().ok()).collect()
    };
    match name {
        "create" => id(v).into_iter().collect(),
        "compose" => cards(v),
        "batch" => {
            let steps = input["commands"].as_array().into_iter().flatten();
            let results = v["results"].as_array().into_iter().flatten();
            steps
                .zip(results)
                .flat_map(|(s, r)| match s["name"].as_str() {
                    Some("create") => id(r).into_iter().collect(),
                    Some("compose") => cards(r),
                    _ => Vec::new(),
                })
                .collect()
        }
        _ => Vec::new(),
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

/// 建一个会话（聊天和每日整理都走这一处）。
pub(crate) fn new_session(engine: &Engine, title: &str) -> Result<Id, String> {
    let out = engine.exec("chat_session", json!({ "title": title }), &Ctx::new(Actor::User)).map_err(|e| e.to_string())?;
    out["id"].as_str().and_then(|s| s.parse().ok()).ok_or_else(|| "新会话没有 id".to_string())
}

/// 这一轮续哪个 CLI 会话（不续聊的本机 CLI 一律不续）：发话和预热按同一个算，常驻进程才对得上。
fn cli_resume(cli: &LocalCli, history: &[Message]) -> Option<(String, u64)> {
    local::resume(history, cli.kind).filter(|_| cli.resumable)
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
        new_session(&self.engine, title)
    }

    /// wake：每发出一个事件后调用一次（界面借它醒来重画，不必一轮进行中每帧空转）；不需要就传 `Arc::new(|| {})`。
    pub fn start(self: &Arc<Self>, session: Id, text: String, picks: Picks, wake: Arc<dyn Fn() + Send + Sync>) -> TurnHandle {
        let (tx, events) = mpsc::channel();
        let cancel = Arc::new(AtomicBool::new(false));
        let (chat, flag) = (self.clone(), cancel.clone());
        let worker = thread::spawn(move || {
            // 取消后也照发：最后的 Action（已写进库的改动）和 Done 都要送到；没人听时 send 失败，丢掉即可。
            let send = |e: SessionEvent| {
                let _ = tx.send(e);
                wake();
            };
            let status = chat.run_with(session, &text, &picks, &flag, &mut |e| send(e));
            send(SessionEvent::Done(status));
        });
        TurnHandle::register(events, cancel, worker)
    }

    /// 预热（打开会话时在后台线程调）：走本机 CLI 时把接着这个会话的常驻进程先起好，第一句话不用等 CLI 起来（一次要几秒）。
    /// 走密钥、或这种 CLI 不常驻时什么也不做。
    pub fn warm(&self, session: Id) -> Result<(), String> {
        let Backend::Local(cli) = &self.backend else { return Ok(()) };
        let history = self.engine.store().messages(session).map_err(|e| e.to_string())?;
        cli.warm(self, cli_resume(cli, &history).as_ref().map(|r| r.0.as_str()))
    }

    /// 阻塞地跑完一轮对话（用户一句话 到 模型说完），返回结束状态。
    pub fn run(&self, session: Id, text: &str, cancel: &AtomicBool, emit: &mut dyn FnMut(SessionEvent)) -> Status {
        self.run_with(session, text, &Picks::default(), cancel, emit)
    }

    /// 同 `run`，用户那句话还附着选中的东西 / 演示要求（`Picks`）。
    pub fn run_with(&self, session: Id, text: &str, picks: &Picks, cancel: &AtomicBool, emit: &mut dyn FnMut(SessionEvent)) -> Status {
        self.turn(session, text, picks, cancel, emit).unwrap_or_else(Status::Failed)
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

    fn turn(&self, session: Id, text: &str, picks: &Picks, cancel: &AtomicBool, emit: &mut dyn FnMut(SessionEvent)) -> Result<Status, String> {
        // 这一轮里改了白板的操作：一轮说完作为"一次动作"交给界面，一键撤销（聊天消息本身不算）。
        let mut done_ops: Vec<String> = Vec::new();
        let mut created: Vec<Id> = Vec::new();
        let result = match &self.backend {
            Backend::Api(provider) => {
                let window = self.open(session, text, picks, None, cancel)?;
                *self.demo.lock().expect("演示板记录锁坏了") = demo_step::Turn { target: picks.target, board: None };
                self.turn_loop(provider.as_ref(), session, &window, cancel, emit, &mut done_ops, &mut created)
            }
            Backend::Local(cli) => {
                let history = self.engine.store().messages(session).map_err(|e| e.to_string())?;
                let resume = cli_resume(cli, &history);
                let since = resume.as_ref().map_or_else(|| history.last().map_or(0, |m| m.seq), |r| r.1);
                self.open(session, text, picks, Some(since), cancel)?;
                let (status, calls) = cli.turn(self, session, resume, since, cancel, emit)?;
                for c in calls {
                    done_ops.extend(c.raw["op"].as_str().map(String::from));
                    created.extend(created_ids(&c.name, &c.args.to_string(), &c.raw));
                }
                Ok(status)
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
        self.hold_all(vec![(name.to_string(), args, label.clone())]);
        render(&json!({ "held": true, "summary": label }), self.engine.store(), &self.engine.settings().output)
    }

    /// 记下待确认（本机 CLI 那一轮里凭据记下的并进来也走这里）；同样的一条只记一次。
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn created_ids_extracts_create_compose_and_batch_cards() {
        let (a, b, c) = (Id(1), Id(2), Id(3));
        assert_eq!(created_ids("create", "{}", &json!({ "id": a.to_string() })), vec![a]);
        assert_eq!(created_ids("compose", "{}", &json!({ "cards": [a.to_string(), b.to_string()] })), vec![a, b]);
        let batch_in = json!({
            "commands": [
                { "name": "create", "args": {} },
                { "name": "place", "args": {} },
                { "name": "compose", "args": {} }
            ]
        })
        .to_string();
        let batch_out = json!({
            "results": [
                { "id": a.to_string() },
                { "instance": Id(9).to_string() },
                { "cards": [b.to_string(), c.to_string()] }
            ]
        });
        assert_eq!(created_ids("batch", &batch_in, &batch_out), vec![a, b, c]);
    }
}
