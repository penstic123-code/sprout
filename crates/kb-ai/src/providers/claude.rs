//! Claude Messages API：reqwest 直接调，SSE 流式 + 工具调用，不用第三方 SDK。
//! 发请求、三个时限、SSE 读取在 http.rs（和 OpenAI 兼容共用），这里只写请求体和事件格式。
//! 格式依据 Anthropic 官方文档（2026-11-24 的 claude-api 参考）：事件 content_block_start / _delta / _stop、
//! message_delta 带 stop_reason；文字 text_delta，工具参数 input_json_delta，思考 thinking_delta + signature_delta。
//! 提示缓存（design/tokens.md 第 1 节；依据 https://platform.claude.com/docs/en/build-with-claude/prompt-caching ，2026-11-25）：
//! 渲染顺序 tools → system → messages，前面一个字节变了后面全失效。所以 system 只放静态提示，最后一块挂显式断点
//! （工具表 + 系统提示总有一个读取点）；顶层 `cache_control` 是自动断点，落在最后一个块上、跟着对话往后移。
//! 两个断点用同一个 TTL（长 TTL 必须排在短的前面，同值就不会违反）。

use std::sync::atomic::AtomicBool;

use kb_domain::{Block, Role, Tokens};
use serde_json::{json, Value};

use super::http;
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
        Block::CanvasRef { .. } | Block::ComponentRef { .. } | Block::Proposal { .. } | Block::DemoStep { .. } | Block::CliSession { .. } | Block::Organized { .. } | Block::Other(_) => return None,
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

fn append(v: &mut Value, field: &str, add: &str) {
    let cur = v[field].as_str().unwrap_or("").to_string();
    v[field] = Value::String(cur + add);
}

/// 一次流里累积的状态：正在收的内容块、停止原因、用量。
#[derive(Default)]
struct Acc {
    slots: Vec<(u64, Slot)>,
    stop: Option<String>,
    tokens: Tokens,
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
            "message_start" => crate::provider::read_usage(&ev["message"]["usage"], &mut self.tokens),
            "message_delta" => {
                self.stop = ev["delta"]["stop_reason"].as_str().map(String::from).or(self.stop.take());
                crate::provider::read_usage(&ev["usage"], &mut self.tokens);
            }
            "error" => return Err(http::api_error(0, &json!({ "error": ev["error"] }).to_string())),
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
    pub(crate) fn stream_with_key(&self, key: &str, req: &TurnRequest, cancel: &AtomicBool, emit: &mut dyn FnMut(ModelEvent)) -> Result<Stop, ModelError> {
        let url = format!("{}/v1/messages", self.conn.base_url.trim_end_matches('/'));
        let mut headers = vec![("x-api-key", key), ("anthropic-version", self.conn.api_version.as_str())];
        if self.task.fallbacks {
            headers.push(("anthropic-beta", "server-side-fallback-2026-07-01"));
        }
        let mut acc = Acc::default();
        http::post_sse(&self.conn.limits, &url, &headers, &self.body(req), cancel, &mut |data| acc.event(data, emit))?;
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
        let key = secret::get(secret::CLAUDE).map_err(ModelError::Api)?.ok_or(ModelError::NoKey)?;
        self.stream_with_key(&key, req, cancel, emit)
    }
}
