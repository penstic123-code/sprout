//! Claude Messages API：reqwest 阻塞版直接调，SSE 流式 + 工具调用，不用第三方 SDK。
//! 格式依据 Anthropic 官方文档（2026-11-24 的 claude-api 参考）：事件 content_block_start / _delta / _stop、
//! message_delta 带 stop_reason；文字 text_delta，工具参数 input_json_delta，思考 thinking_delta + signature_delta。

use std::{
    io::BufReader,
    sync::atomic::{AtomicBool, Ordering},
    time::{Duration, Instant},
};

use kb_domain::{Block, Role};
use serde_json::{json, Value};

use super::sse;
use crate::{
    provider::{ModelError, ModelEvent, ModelProvider, Stop, ToolDef, TurnRequest},
    secret,
    settings::ClaudeSettings,
};

pub struct Claude {
    cfg: ClaudeSettings,
}

impl Claude {
    pub fn new(cfg: ClaudeSettings) -> Claude {
        Claude { cfg }
    }

    fn body(&self, req: &TurnRequest) -> Value {
        let mut b = json!({
            "model": self.cfg.model,
            "max_tokens": self.cfg.max_output_tokens,
            "stream": true,
            "system": req.system.iter().map(|t| json!({ "type": "text", "text": t })).collect::<Vec<_>>(),
            "tools": req.tools.iter().map(tool).collect::<Vec<_>>(),
            "messages": messages(&req.history),
            "thinking": { "type": "adaptive" },
            "output_config": { "effort": self.cfg.effort },
        });
        if self.cfg.fallbacks {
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
        Block::Text { text } => json!({ "type": "text", "text": text }),
        Block::ToolUse { id, name, input } => {
            json!({ "type": "tool_use", "id": id, "name": name, "input": serde_json::from_str::<Value>(input).ok().filter(Value::is_object).unwrap_or_else(|| json!({})) })
        }
        Block::ToolResult { id, output, is_error } => json!({ "type": "tool_result", "tool_use_id": id, "content": output, "is_error": is_error }),
        Block::Thinking { raw } => serde_json::from_str(raw).ok()?,
        // 白板嵌入是给人看的，模型已经从 embed 的工具结果知道了。
        Block::CanvasRef { .. } | Block::ProgressRef { .. } => return None,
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

impl ModelProvider for Claude {
    fn name(&self) -> &str {
        "claude"
    }

    fn stream(&self, req: &TurnRequest, cancel: &AtomicBool, emit: &mut dyn FnMut(ModelEvent)) -> Result<Stop, ModelError> {
        let key = secret::get().map_err(ModelError::Api)?.ok_or(ModelError::NoKey)?;
        let client = reqwest::blocking::Client::builder()
            .connect_timeout(Duration::from_secs(15))
            // 这个值同时是每次读的上限：读超时只是"醒来看一眼有没有取消"，总时限由下面的 deadline 管。
            .timeout(Duration::from_secs(self.cfg.cancel_poll_secs))
            .build()
            .map_err(net_error)?;
        let mut rq = client
            .post(format!("{}/v1/messages", self.cfg.base_url.trim_end_matches('/')))
            .header("x-api-key", key)
            .header("anthropic-version", &self.cfg.api_version)
            .json(&self.body(req));
        if self.cfg.fallbacks {
            rq = rq.header("anthropic-beta", "server-side-fallback-2026-07-01");
        }
        let resp = rq.send().map_err(net_error)?;
        let status = resp.status();
        if !status.is_success() {
            return Err(api_error(status.as_u16(), &resp.text().unwrap_or_default()));
        }

        let deadline = Instant::now() + Duration::from_secs(self.cfg.timeout_secs);
        let mut r = sse::Sse::new(BufReader::new(resp));
        let mut slots: Vec<(u64, Slot)> = Vec::new();
        let mut stop = None;
        loop {
            if cancel.load(Ordering::Relaxed) {
                return Err(ModelError::Cancelled);
            }
            let next = match r.next_data() {
                Ok(n) => n,
                Err(e) if e.kind() == std::io::ErrorKind::TimedOut => {
                    if Instant::now() >= deadline {
                        return Err(ModelError::Timeout);
                    }
                    continue;
                }
                Err(_) => return Err(ModelError::Offline),
            };
            let Some(data) = next else { break };
            let Ok(ev) = serde_json::from_str::<Value>(&data) else { continue };
            let index = ev["index"].as_u64().unwrap_or(0);
            match ev["type"].as_str().unwrap_or("") {
                "content_block_start" => {
                    let b = &ev["content_block"];
                    let slot = match b["type"].as_str() {
                        Some("text") => Slot::Text,
                        Some("tool_use") => Slot::Tool { id: b["id"].as_str().unwrap_or("").into(), name: b["name"].as_str().unwrap_or("").into(), json: String::new() },
                        _ => Slot::Opaque(b.clone()),
                    };
                    slots.push((index, slot));
                }
                "content_block_delta" => {
                    let d = &ev["delta"];
                    let Some((_, slot)) = slots.iter_mut().find(|(i, _)| *i == index) else { continue };
                    match (d["type"].as_str(), slot) {
                        (Some("text_delta"), _) => emit(ModelEvent::Text(d["text"].as_str().unwrap_or("").into())),
                        (Some("input_json_delta"), Slot::Tool { json, .. }) => json.push_str(d["partial_json"].as_str().unwrap_or("")),
                        (Some("thinking_delta"), Slot::Opaque(v)) => append(v, "thinking", d["thinking"].as_str().unwrap_or("")),
                        (Some("signature_delta"), Slot::Opaque(v)) => v["signature"] = d["signature"].clone(),
                        _ => {}
                    }
                }
                "content_block_stop" => {
                    let Some(at) = slots.iter().position(|(i, _)| *i == index) else { continue };
                    match slots.remove(at).1 {
                        Slot::Text => {}
                        // 参数空 = 没有参数；收不齐的 JSON 原样交出去，命令层会报"参数不对"回给模型。
                        Slot::Tool { id, name, json } => emit(ModelEvent::Block(Block::ToolUse { id, name, input: if json.is_empty() { "{}".into() } else { json } })),
                        Slot::Opaque(v) => emit(ModelEvent::Block(Block::Thinking { raw: v.to_string() })),
                    }
                }
                "message_delta" => {
                    stop = ev["delta"]["stop_reason"].as_str().map(String::from).or(stop);
                }
                "error" => return Err(api_error(0, &json!({ "error": ev["error"] }).to_string())),
                "message_stop" => break,
                _ => {}
            }
        }
        match stop.as_deref() {
            Some("tool_use") => Ok(Stop::ToolUse),
            Some("max_tokens") => Ok(Stop::MaxTokens),
            Some("refusal") => Ok(Stop::Refusal),
            Some(_) => Ok(Stop::EndTurn),
            None => Err(ModelError::Api("流提前结束".into())),
        }
    }
}
