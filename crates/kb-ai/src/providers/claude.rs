//! Claude Messages API：reqwest 直接调，SSE 流式 + 工具调用，不用第三方 SDK。
//! 为什么在这里起一个只跑这一个请求的小异步运行时：reqwest 阻塞版的 `timeout` 同时管"等响应头"和"每次读"，
//! 两个时限分不开，也没法在等响应头时被取消打断。异步版里自己分片等，三个时限各管各的（见 `wait`）。
//! 格式依据 Anthropic 官方文档（2026-11-24 的 claude-api 参考）：事件 content_block_start / _delta / _stop、
//! message_delta 带 stop_reason；文字 text_delta，工具参数 input_json_delta，思考 thinking_delta + signature_delta。
//! 提示缓存（design/tokens.md 第 1 节；依据 https://platform.claude.com/docs/en/build-with-claude/prompt-caching ，2026-11-25）：
//! 渲染顺序 tools → system → messages，前面一个字节变了后面全失效。所以 system 只放静态提示，最后一块挂显式断点
//! （工具表 + 系统提示总有一个读取点）；顶层 `cache_control` 是自动断点，落在最后一个块上、跟着对话往后移。
//! 两个断点用同一个 TTL（长 TTL 必须排在短的前面，同值就不会违反）。

use std::{
    future::Future,
    sync::atomic::{AtomicBool, Ordering},
    time::{Duration, Instant},
};

use kb_domain::{Block, Role, Tokens};
use serde_json::{json, Value};

use super::sse;
use crate::{
    provider::{ModelError, ModelEvent, ModelProvider, Stop, ToolDef, TurnRequest},
    secret,
    settings::{ClaudeConn, TaskModel},
};

pub struct Claude {
    conn: ClaudeConn,
    /// 这一个实例负责的那种任务的模型和参数（每种任务一个实例）。
    task: TaskModel,
    /// 两个缓存断点的 `cache_control`（`[ai.cache] ttl`）。
    cache: Value,
}

impl Claude {
    pub fn new(conn: ClaudeConn, task: TaskModel, cache_ttl: String) -> Claude {
        Claude { conn, task, cache: json!({ "type": "ephemeral", "ttl": cache_ttl }) }
    }

    pub(crate) fn body(&self, req: &TurnRequest) -> Value {
        let mut b = json!({
            "model": self.task.model,
            "max_tokens": self.task.max_output_tokens,
            "stream": true,
            "cache_control": self.cache,
            "system": [{ "type": "text", "text": req.system, "cache_control": self.cache }],
            "tools": req.tools.iter().map(tool).collect::<Vec<_>>(),
            "messages": messages(&req.history),
            "thinking": { "type": "adaptive" },
            "output_config": { "effort": self.task.effort },
        });
        if self.task.fallbacks {
            b["fallbacks"] = json!("default");
        }
        b
    }
}

/// `eager_input_streaming`：大参数边生成边到；代价是参数可能不完整，收到后交给命令层校验（参数不对会作为工具错误回给模型）。
fn tool(t: &ToolDef) -> Value {
    json!({ "name": t.name, "description": t.description, "input_schema": t.schema, "eager_input_streaming": true })
}

fn block(b: &Block) -> Option<Value> {
    Some(match b {
        // 白板概要、压缩摘要、随话附的选中只给模型看：就是一段文字。
        Block::Text { text } | Block::Context { text } | Block::Compact { text, .. } | Block::Picks { text, .. } => json!({ "type": "text", "text": text }),
        Block::ToolUse { id, name, input } => {
            json!({ "type": "tool_use", "id": id, "name": name, "input": serde_json::from_str::<Value>(input).ok().filter(Value::is_object).unwrap_or_else(|| json!({})) })
        }
        Block::ToolResult { id, output, is_error } => json!({ "type": "tool_result", "tool_use_id": id, "content": output, "is_error": is_error }),
        Block::Thinking { raw } => serde_json::from_str(raw).ok()?,
        // 白板嵌入、待确认、演示步骤、本机 CLI 的会话记号以及未知块不发给模型。
        Block::CanvasRef { .. } | Block::ComponentRef { .. } | Block::Proposal { .. } | Block::DemoStep { .. } | Block::ClaudeSession { .. } | Block::Organized { .. } | Block::Other(_) => return None,
    })
}

fn messages(history: &[(Role, Vec<Block>)]) -> Vec<Value> {
    history
        .iter()
        .filter_map(|(role, blocks)| {
            let content: Vec<Value> = blocks.iter().filter_map(block).collect();
            let role = if *role == Role::User { "user" } else { "assistant" };
            (!content.is_empty()).then(|| json!({ "role": role, "content": content }))
        })
        .collect()
}

/// 流里正在收的一个内容块。
enum Slot {
    Text,
    Tool { id: String, name: String, json: String },
    /// thinking / redacted_thinking：整块 JSON，边收边补。
    Opaque(Value),
}

fn api_error(status: u16, body: &str) -> ModelError {
    if status == 401 || status == 403 {
        return ModelError::Auth;
    }
    let msg = serde_json::from_str::<Value>(body).ok().and_then(|v| v["error"]["message"].as_str().map(String::from)).unwrap_or_else(|| format!("HTTP {status}"));
    ModelError::Api(msg)
}

fn net_error(e: reqwest::Error) -> ModelError {
    if e.is_timeout() {
        ModelError::Timeout
    } else if e.is_connect() {
        ModelError::Offline
    } else {
        ModelError::Api(e.to_string())
    }
}

fn append(v: &mut Value, field: &str, add: &str) {
    let cur = v[field].as_str().unwrap_or("").to_string();
    v[field] = Value::String(cur + add);
}

/// 等一个 future 做完，每隔 `poll` 醒来看一眼有没有取消，到 `until` 还没好就算超时。
/// 同一个 future 一直 poll 到底（只是分片等），所以醒来不丢数据；返回就是丢掉 future，连接随之断开。
async fn wait<F: Future>(fut: F, cancel: &AtomicBool, poll: Duration, until: Instant) -> Result<F::Output, ModelError> {
    let mut fut = Box::pin(fut);
    loop {
        if cancel.load(Ordering::Relaxed) {
            return Err(ModelError::Cancelled);
        }
        let left = until.saturating_duration_since(Instant::now());
        if left.is_zero() {
            return Err(ModelError::Timeout);
        }
        if let Ok(v) = tokio::time::timeout(poll.min(left), &mut fut).await {
            return Ok(v);
        }
    }
}

/// 一次流里累积的状态：正在收的内容块、停止原因、用量。
#[derive(Default)]
struct Acc {
    slots: Vec<(u64, Slot)>,
    stop: Option<String>,
    tokens: Tokens,
}

/// 用量字段（官方 prompt-caching 文档 2026-11-25）：message_start.message.usage 带三项输入，
/// message_delta.usage 带累计的 output_tokens（也可能再带一遍输入）。都是累计值，出现就覆盖。
fn read_usage(u: &Value, t: &mut Tokens) {
    for (key, slot) in [("input_tokens", &mut t.input), ("cache_creation_input_tokens", &mut t.cache_write), ("cache_read_input_tokens", &mut t.cache_read), ("output_tokens", &mut t.output)] {
        if let Some(n) = u[key].as_u64() {
            *slot = n;
        }
    }
}

impl Acc {
    /// 处理一个事件；返回 true = 收到 message_stop。
    fn event(&mut self, data: &str, emit: &mut dyn FnMut(ModelEvent)) -> Result<bool, ModelError> {
        let Ok(ev) = serde_json::from_str::<Value>(data) else { return Ok(false) };
        let index = ev["index"].as_u64().unwrap_or(0);
        match ev["type"].as_str().unwrap_or("") {
            "content_block_start" => {
                let b = &ev["content_block"];
                let slot = match b["type"].as_str() {
                    Some("text") => Slot::Text,
                    Some("tool_use") => Slot::Tool { id: b["id"].as_str().unwrap_or("").into(), name: b["name"].as_str().unwrap_or("").into(), json: String::new() },
                    _ => Slot::Opaque(b.clone()),
                };
                self.slots.push((index, slot));
            }
            "content_block_delta" => {
                let d = &ev["delta"];
                let Some((_, slot)) = self.slots.iter_mut().find(|(i, _)| *i == index) else { return Ok(false) };
                match (d["type"].as_str(), slot) {
                    (Some("text_delta"), _) => emit(ModelEvent::Text(d["text"].as_str().unwrap_or("").into())),
                    (Some("input_json_delta"), Slot::Tool { json, .. }) => json.push_str(d["partial_json"].as_str().unwrap_or("")),
                    (Some("thinking_delta"), Slot::Opaque(v)) => append(v, "thinking", d["thinking"].as_str().unwrap_or("")),
                    (Some("signature_delta"), Slot::Opaque(v)) => v["signature"] = d["signature"].clone(),
                    _ => {}
                }
            }
            "content_block_stop" => {
                let Some(at) = self.slots.iter().position(|(i, _)| *i == index) else { return Ok(false) };
                match self.slots.remove(at).1 {
                    Slot::Text => {}
                    // 参数空 = 没有参数；收不齐的 JSON 原样交出去，命令层会报"参数不对"回给模型。
                    Slot::Tool { id, name, json } => emit(ModelEvent::Block(Block::ToolUse { id, name, input: if json.is_empty() { "{}".into() } else { json } })),
                    Slot::Opaque(v) => emit(ModelEvent::Block(Block::Thinking { raw: v.to_string() })),
                }
            }
            "message_start" => read_usage(&ev["message"]["usage"], &mut self.tokens),
            "message_delta" => {
                self.stop = ev["delta"]["stop_reason"].as_str().map(String::from).or(self.stop.take());
                read_usage(&ev["usage"], &mut self.tokens);
            }
            "error" => return Err(api_error(0, &json!({ "error": ev["error"] }).to_string())),
            "message_stop" => {
                emit(ModelEvent::Usage(self.tokens));
                return Ok(true);
            }
            _ => {}
        }
        Ok(false)
    }
}

impl Claude {
    /// 与 `stream` 相同，密钥由调用方给（测试不碰凭据管理器）。
    /// 三个时限分开，都来自设置：`timeout_secs` 整个请求的总时限；`header_wait_secs` 发出请求后等响应头；
    /// `cancel_poll_secs` 等任何东西时每隔多久醒来看一眼取消。
    pub(crate) fn stream_with_key(&self, key: &str, req: &TurnRequest, cancel: &AtomicBool, emit: &mut dyn FnMut(ModelEvent)) -> Result<Stop, ModelError> {
        let rt = tokio::runtime::Builder::new_current_thread().enable_all().build().map_err(|e| ModelError::Api(e.to_string()))?;
        rt.block_on(self.run(key, req, cancel, emit))
    }

    async fn run(&self, key: &str, req: &TurnRequest, cancel: &AtomicBool, emit: &mut dyn FnMut(ModelEvent)) -> Result<Stop, ModelError> {
        let start = Instant::now();
        let deadline = start + Duration::from_secs(self.conn.timeout_secs);
        let poll = Duration::from_secs(self.conn.cancel_poll_secs);
        let client = reqwest::Client::builder().connect_timeout(Duration::from_secs(15)).build().map_err(net_error)?;
        let mut rq = client
            .post(format!("{}/v1/messages", self.conn.base_url.trim_end_matches('/')))
            .header("x-api-key", key)
            .header("anthropic-version", &self.conn.api_version)
            .json(&self.body(req));
        if self.task.fallbacks {
            rq = rq.header("anthropic-beta", "server-side-fallback-2026-07-01");
        }
        let header_until = deadline.min(start + Duration::from_secs(self.conn.header_wait_secs));
        let mut resp = wait(rq.send(), cancel, poll, header_until).await?.map_err(net_error)?;
        let status = resp.status();
        if !status.is_success() {
            let body = wait(resp.text(), cancel, poll, deadline).await?.unwrap_or_default();
            return Err(api_error(status.as_u16(), &body));
        }

        let mut sse = sse::Sse::default();
        let mut acc = Acc::default();
        'stream: loop {
            while let Some(data) = sse.next_data() {
                if acc.event(&data, emit)? {
                    break 'stream;
                }
            }
            match wait(resp.chunk(), cancel, poll, deadline).await?.map_err(|_| ModelError::Offline)? {
                Some(c) => sse.push(&c),
                None => {
                    if let Some(data) = sse.finish() {
                        acc.event(&data, emit)?;
                    }
                    break;
                }
            }
        }
        match acc.stop.as_deref() {
            Some("tool_use") => Ok(Stop::ToolUse),
            Some("max_tokens") => Ok(Stop::MaxTokens),
            Some("refusal") => Ok(Stop::Refusal),
            Some(_) => Ok(Stop::EndTurn),
            None => Err(ModelError::Api("流提前结束".into())),
        }
    }
}

impl ModelProvider for Claude {
    fn name(&self) -> &str {
        "claude"
    }

    fn model(&self) -> &str {
        &self.task.model
    }

    fn stream(&self, req: &TurnRequest, cancel: &AtomicBool, emit: &mut dyn FnMut(ModelEvent)) -> Result<Stop, ModelError> {
        let key = secret::get().map_err(ModelError::Api)?.ok_or(ModelError::NoKey)?;
        self.stream_with_key(&key, req, cancel, emit)
    }
}
