//! `agy --output-format stream-json` 一行一个 JSON，读成会话循环要的几种事件（local/stream.rs）。只读不做事。
//! 认的行：`init`（会话 id、模型）、`step_update`（`agent_response` 的 `text_delta`、`tool` 里的 `call_mcp_tool`）、`result`（用量和结束状态）。

use std::time::{SystemTime, UNIX_EPOCH};

use kb_domain::{Block, Tokens};
use serde_json::Value;

use crate::local::{failure, plain, Event, Local, Parse};

pub(crate) struct Parser {
    /// 调用 id 的前缀：避免不同轮次或换回 API 接法时调用 id 重名。
    prefix: String,
    /// 当前一段正在增量接收的文字。
    text: String,
    /// 已经发过"开始调用"的 step_index（完成时不再重发）。
    started: Vec<u64>,
}

impl Default for Parser {
    fn default() -> Self {
        let nanos = SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| d.as_nanos());
        Parser { prefix: format!("ag{nanos:x}_"), text: String::new(), started: Vec::new() }
    }
}

impl Parse for Parser {
    fn line(&mut self, line: &str) -> Vec<Event> {
        let Ok(v) = serde_json::from_str::<Value>(line) else { return Vec::new() };
        match v["event"].as_str() {
            Some("init") => vec![Event::Init {
                session: plain(&v["conversation_id"]),
                model: plain(&v["init"]["model"]),
                connected: true,
            }],
            Some("step_update") => self.step(&v["step_update"]),
            Some("result") => {
                let r = &v["result"];
                let mut out = Vec::new();
                if !self.text.is_empty() {
                    out.push(Event::Blocks(vec![Block::Text { text: std::mem::take(&mut self.text) }]));
                }
                if r["usage"].is_object() {
                    out.push(Event::Usage(tokens(&r["usage"])));
                }
                let ok = r["status"] == "SUCCESS";
                let failed = (!ok).then(|| {
                    let said = plain(&r["error"]);
                    failure(Local::Gemini, None, false, &said)
                });
                out.push(Event::End { failed });
                out
            }
            _ => Vec::new(),
        }
    }
}

impl Parser {
    fn step(&mut self, s: &Value) -> Vec<Event> {
        match s["step_type"].as_str() {
            Some("agent_response") => {
                let mut out = Vec::new();
                let delta = plain(&s["text_delta"]);
                if !delta.is_empty() {
                    self.text.push_str(&delta);
                    out.push(Event::Delta(delta));
                }
                if s["state"] == "DONE" && !self.text.is_empty() {
                    out.push(Event::Blocks(vec![Block::Text { text: std::mem::take(&mut self.text) }]));
                }
                out
            }
            Some("tool") if s["tool_name"] == "call_mcp_tool" => {
                let idx = s["step_index"].as_u64().unwrap_or(0);
                let info = &s["tool_info"];
                let params = &info["parameters"];
                let mut out = Vec::new();
                if !self.started.contains(&idx) {
                    self.started.push(idx);
                    let mut blocks = Vec::new();
                    if !self.text.is_empty() {
                        blocks.push(Block::Text { text: std::mem::take(&mut self.text) });
                    }
                    let id = format!("{}{idx}", self.prefix);
                    let name = plain(&params["ToolName"]);
                    let input = if params["Arguments"].is_null() { "{}".into() } else { params["Arguments"].to_string() };
                    blocks.push(Block::ToolUse { id, name, input });
                    out.push(Event::Blocks(blocks));
                }
                if s["state"] == "DONE" {
                    let id = format!("{}{idx}", self.prefix);
                    let is_error = !info["error"].is_null();
                    let output = if is_error {
                        let msg = plain(&info["error"]);
                        if msg.is_empty() { plain(&info["output"]) } else { msg }
                    } else {
                        plain(&info["output"])
                    };
                    out.push(Event::Results(vec![Block::ToolResult { id, output, is_error }]));
                }
                out
            }
            _ => Vec::new(),
        }
    }
}

fn tokens(u: &Value) -> Tokens {
    let n = |k: &str| u[k].as_u64().unwrap_or(0);
    Tokens {
        input: n("input_tokens"),
        cache_write: 0,
        cache_read: n("cache_read_tokens"),
        output: n("output_tokens"),
    }
}
