//! 会话循环：每一轮 = 系统提示 + 工具定义 + 最近消息（chat-ai.md）；活跃白板概要随用户那句话存进消息（board_context.rs）。
//! 模型要调工具就以 `actor = ai` 加会话 id 走命令层，结果回给模型，直到它不再调工具。
//! 消息在一轮说完时整条写入（一条消息一条操作日志记录）；流式的文字增量只走事件。
//!
//! 请求的前缀要逐字节稳定（design/tokens.md 第 1 节）：提示缓存按前缀命中；保留思考的签名绑定它前面的整段前缀，
//! 改了前面的任何东西，后面的思考块就失效，开了强制检查的账号直接 400
//! （依据：https://platform.claude.com/docs/en/about-claude/models/migration-guide 的 Opus 5.5 / Sonnet 5.5 各节，2026-11-25）。
//! 所以：system 每轮不重建；一轮里请求带哪些消息只在开头定一次（`Window`）；之后只往后追加。

use std::{
    sync::{
        atomic::{AtomicBool, Ordering},
        mpsc::{self, Receiver},
        Arc,
    },
    thread,
};

use kb_command::{canvas_summary, Ctx, Engine};
use kb_domain::{Actor, Block, Id, Role, Tokens, Usage};
use serde_json::{json, Value};

use crate::{
    board_context,
    event::{SessionEvent, Status},
    instant_suggest,
    provider::{ModelError, ModelEvent, ModelProvider, Stop, ToolDef, TurnRequest},
    settings::{AiSettings, Settings, Task},
    tools,
};

const SYSTEM_PROMPT: &str = include_str!("../../../assets/prompts/system.md");
/// 超限时给模型的工具结果；循环靠它判断是不是因为上限停的。
/// 成功后在聊天里插入组件卡的工具（工具名，组件 kind）：加一种组件就在这里加一行。
const COMPONENT_TOOLS: &[(&str, &str)] = &[("update_progress", kb_domain::progress::KIND), ("update_relation_board", kb_domain::relation_board::KIND)];
const OVER_LIMIT: &str = "超过本轮工具调用上限";

pub struct Chat {
    engine: Arc<Engine>,
    provider: Arc<dyn ModelProvider>,
    ai: AiSettings,
    tools: Vec<ToolDef>,
    system: String,
    /// 用量表里记的活的种类（design/tokens.md 第 7 节）：chat / hard / routine，和这个会话用的模型是同一种。
    task: Task,
    /// 请求只带 seq 大于它的消息：聊天是 0（全部），整理设成这次整理开始前的最后一条（只带当天的）。
    since: u64,
    /// 这一轮记下的"待确认"（`ai.hold` 里的工具不执行，只记在这里，由调用方写进摘要）。
    held: std::sync::Mutex<Vec<Block>>,
    /// 执行工具时的 `Ctx::deny`：不交给模型的（tools_exclude）加上要确认的（hold）。
    /// 要确认的也禁，是因为夹在 batch 里会被直接执行、绕过确认；命令层每一步都查 deny，就退回给模型。
    deny: Vec<String>,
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

/// 一次工具调用新建的卡：直接调的 `create`，或 `batch` 里名为 `create` 的步骤（结果和步骤一一对应）。
fn created_ids(name: &str, input: &str, out: &str) -> Vec<Id> {
    let input: Value = serde_json::from_str(input).unwrap_or_default();
    let Ok(v) = serde_json::from_str::<Value>(out) else { return Vec::new() };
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

/// 用户发话（不是装工具结果的那种用户消息）：请求的历史要从这样一条开始，免得开头是没有对应调用的结果。
fn is_prompt(m: &kb_domain::Message) -> bool {
    m.role == Role::User && !m.blocks.iter().any(|b| matches!(b, Block::ToolResult { .. }))
}

/// 一轮请求带的消息：会话里下标 `start` 起；`prompt` 是本轮用户那句话的下标；`strip` = 去掉它之前的思考块。
struct Window {
    start: usize,
    prompt: usize,
    strip: bool,
}

/// 窗口起点：不早于 `anchor`，最多最近 `keep` 条，但不晚于最后一条（本轮这句话）；再往后找到第一条用户发话。
/// `prompts[i]` = 第 i 条是不是用户发话，最后一条是本轮这句话（一定是）。
fn window_start(prompts: &[bool], anchor: usize, keep: usize) -> usize {
    let last = prompts.len() - 1;
    let from = prompts.len().saturating_sub(keep).max(anchor).min(last);
    from + prompts[from..].iter().position(|p| *p).expect("最后一条是本轮这句话")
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
    pub fn new(engine: Arc<Engine>, provider: Arc<dyn ModelProvider>, settings: &Settings) -> Result<Chat, String> {
        Chat::with(engine, provider, settings.ai.clone(), SYSTEM_PROMPT, Task::Chat)
    }

    /// 换系统提示、换工具排除表和上限的会话（每日整理用）；其余循环完全一样。`task` 是用量表里的活的种类。
    pub fn with(engine: Arc<Engine>, provider: Arc<dyn ModelProvider>, ai: AiSettings, system: &str, task: Task) -> Result<Chat, String> {
        let tools = tools::defs(&ai)?;
        let deny = ai.tools_exclude.iter().chain(&ai.hold).cloned().collect();
        Ok(Chat { engine, provider, ai, tools, system: system.into(), task, since: 0, held: Default::default(), deny })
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
    pub fn start(self: &Arc<Self>, session: Id, canvas: Option<Id>, text: String, wake: Arc<dyn Fn() + Send + Sync>) -> TurnHandle {
        let (tx, events) = mpsc::channel();
        let cancel = Arc::new(AtomicBool::new(false));
        let (chat, flag) = (self.clone(), cancel.clone());
        thread::spawn(move || {
            // 取消后也照发：最后的 Action（已写进库的改动）和 Done 都要送到；没人听时 send 失败，丢掉即可。
            let send = |e: SessionEvent| {
                let _ = tx.send(e);
                wake();
            };
            let status = chat.run(session, canvas, &text, &flag, &mut |e| send(e));
            send(SessionEvent::Done(status));
        });
        TurnHandle { events, cancel }
    }

    /// 阻塞地跑完一轮对话（用户一句话 到 模型说完），返回结束状态。
    pub fn run(&self, session: Id, canvas: Option<Id>, text: &str, cancel: &AtomicBool, emit: &mut dyn FnMut(SessionEvent)) -> Status {
        self.turn(session, canvas, text, cancel, emit).unwrap_or_else(Status::Failed)
    }

    /// 按顺序追加几条消息，一次操作（工具调用和结果要一起写，见 kb-command chat_append）。
    pub(crate) fn append(&self, session: Id, messages: &[(Role, &[Block])], actor: Actor) -> Result<(), String> {
        let ctx = Ctx { session: Some(session.to_string()), ..Ctx::new(actor) };
        let messages: Vec<Value> = messages.iter().map(|(role, blocks)| json!({ "role": role, "blocks": blocks })).collect();
        let args = json!({ "session": session, "messages": messages });
        self.engine.exec("chat_append", args, &ctx).map(|_| ()).map_err(|e| e.to_string())
    }

    /// 本轮请求带的消息：开头定一次，整轮工具循环不变；再在用户那句话前面附上白板概要（有变化才附），写进会话。
    fn open(&self, session: Id, canvas: Option<Id>, text: &str) -> Result<Window, String> {
        let all = self.engine.store().messages(session).map_err(|e| e.to_string())?;
        let anchor = all.iter().position(|m| m.seq > self.since).unwrap_or(all.len());
        // 本轮这句话还没写进去，先当它排在最后。
        let prompts: Vec<bool> = all.iter().map(is_prompt).chain([true]).collect();
        let start = window_start(&prompts, anchor, self.ai.history_messages);
        let sent: Vec<&str> = all[start..].iter().flat_map(|m| &m.blocks).filter_map(|b| if let Block::Context { text } = b { Some(text.as_str()) } else { None }).collect();
        let lines = canvas_summary(&self.engine.store().snapshot(), canvas, self.ai.summary_max_items);
        let blocks: Vec<Block> = board_context::context(&sent, &lines).map(|text| Block::Context { text }).into_iter().chain([Block::Text { text: text.into() }]).collect();
        self.append(session, &[(Role::User, &blocks[..])], Actor::User)?;
        // 窗口从会话中途起（滑动窗口挪过了）：之前几轮的思考块是在更长的前缀下产生的，已经失效，全部去掉。
        // 去掉开头一段思考块是官方允许的（保留思考：只删开头一段、结尾一段或全部，后面的仍有效）；本轮新的思考块照常回传。
        Ok(Window { start, prompt: all.len(), strip: start > anchor })
    }

    fn request(&self, session: Id, w: &Window) -> Result<TurnRequest, String> {
        let all = self.engine.store().messages(session).map_err(|e| e.to_string())?;
        let history = all[w.start..]
            .iter()
            .enumerate()
            .map(|(i, m)| {
                let old = w.strip && w.start + i < w.prompt;
                (m.role, m.blocks.iter().filter(|b| !(old && matches!(b, Block::Thinking { .. }))).cloned().collect())
            })
            .collect();
        Ok(TurnRequest { system: self.system.clone(), tools: self.tools.clone(), history })
    }

    fn turn(&self, session: Id, canvas: Option<Id>, text: &str, cancel: &AtomicBool, emit: &mut dyn FnMut(SessionEvent)) -> Result<Status, String> {
        let window = self.open(session, canvas, text)?;
        // 这一轮里改了白板的操作：一轮说完作为"一次动作"交给界面，一键撤销（聊天消息本身不算）。
        let mut done_ops: Vec<String> = Vec::new();
        let mut created: Vec<Id> = Vec::new();
        let result = self.turn_loop(session, &window, cancel, emit, &mut done_ops, &mut created);
        // 新卡当场建议：和这一轮的其余操作同属一次动作（一键撤销连建议一起撤）；已取消的轮不做。
        if !cancel.load(Ordering::Relaxed) {
            let ctx = Ctx { session: Some(session.to_string()), model: Some(self.provider.model().to_string()), ..Ctx::new(Actor::Ai) };
            done_ops.extend(instant_suggest::run(&self.engine, &ctx, &created, &self.ai));
        }
        if !done_ops.is_empty() {
            emit(SessionEvent::Action(done_ops));
        }
        result
    }

    fn turn_loop(&self, session: Id, window: &Window, cancel: &AtomicBool, emit: &mut dyn FnMut(SessionEvent), done_ops: &mut Vec<String>, created: &mut Vec<Id>) -> Result<Status, String> {
        let mut calls = 0;
        loop {
            let req = self.request(session, window)?;
            let mut blocks: Vec<Block> = Vec::new();
            let mut used: Option<Tokens> = None;
            let stopped = self.provider.stream(&req, cancel, &mut |ev| match ev {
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
                let usage = Usage { session, task: self.task.name().into(), model: self.provider.model().into(), tokens };
                // 用量丢了就丢了（ownership.md），不为它中断整轮。
                if let Err(e) = self.engine.store().add_usage(usage) {
                    eprintln!("add_usage failed: {e}");
                }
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
                    Ok((out, c, op)) => {
                        done_ops.extend(op);
                        created.extend(created_ids(name, input, &out));
                        (out, false, c)
                    }
                    Err(m) => (m, true, None),
                };
                emit(SessionEvent::ToolResult { id: id.clone(), output: output.clone(), is_error });
                results.push(Block::ToolResult { id: id.clone(), output, is_error });
                shown.push(b.clone());
                // embed、更新组件的工具：在这条工具调用的位置插入白板或组件卡。
                if let Some(block) = embedded {
                    emit(match block.clone() {
                        Block::ComponentRef { component_id, rev, kind } => SessionEvent::Component { component_id, rev, kind },
                        Block::CanvasRef { canvas_id, rev } => SessionEvent::Canvas { canvas_id, rev },
                        _ => unreachable!("call 只返回这两种嵌入块"),
                    });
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
    fn hold(&self, name: &str, args: Value, ctx: &Ctx) -> Result<String, String> {
        let out = self.engine.preview(name, args.clone(), ctx).map_err(|e| e.to_string())?;
        let label = out["summary"].as_str().unwrap_or(name).to_string();
        let block = Block::Proposal { tool: name.into(), input: args.to_string(), label: label.clone(), accepted: false, declined: false };
        let mut held = self.held.lock().expect("待确认表锁坏了");
        if !held.contains(&block) {
            held.push(block);
        }
        Ok(json!({ "held": true, "summary": label }).to_string())
    }

    /// 取走记下的"待确认"。
    pub fn take_held(&self) -> Vec<Block> {
        std::mem::take(&mut *self.held.lock().expect("待确认表锁坏了"))
    }

    /// 执行一个工具调用。成功返回（给模型的结果文字，embed 时的白板引用，写入时的操作 id）；失败返回给模型看的错误文字。
    /// 版本冲突和其他命令错误一样原样返回，模型重新读再改。
    fn call(&self, session: Id, name: &str, input: &str) -> Result<(String, Option<Block>, Option<String>), String> {
        let args: Value = serde_json::from_str(input).map_err(|e| format!("参数不是合法 JSON：{e}"))?;
        if name == tools::EMBED {
            let snap = self.engine.store().snapshot();
            let want = args["canvas_id"].as_str().ok_or("缺少 canvas_id")?;
            let region = snap.region_named(want).ok_or_else(|| format!("找不到白板：{want}"))?;
            let out = json!({ "canvas_id": region.id, "rev": snap.rev }).to_string();
            return Ok((out, Some(Block::CanvasRef { canvas_id: region.id, rev: snap.rev }), None));
        }
        // 能不能用由命令层判断（只归用户的标记 + deny），这里不另查名单。
        let ctx = |deny: &[String]| Ctx { session: Some(session.to_string()), model: Some(self.provider.model().to_string()), deny: deny.to_vec(), ..Ctx::new(Actor::Ai) };
        if self.ai.hold.iter().any(|h| h == name) {
            return self.hold(name, args, &ctx(&self.ai.tools_exclude)).map(|out| (out, None, None));
        }
        let v = self.engine.exec(name, args, &ctx(&self.deny)).map_err(|e| e.to_string())?;
        let op = v["op"].as_str().map(String::from);
        let card = COMPONENT_TOOLS.iter().find(|(tool, _)| *tool == name).and_then(|(_, kind)| {
            Some(Block::ComponentRef { component_id: v["component"].as_str()?.parse().ok()?, rev: v["rev"].as_u64()?, kind: (*kind).into() })
        });
        Ok((v.to_string(), card, op))
    }
}
