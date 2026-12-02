//! `claude -p --output-format stream-json --include-partial-messages` 一行一个 JSON，读成会话循环要的几种事件。只读不做事。
//! 认的行（录样见 stream_sample.jsonl，Claude Code 2.1.302）：`system/init`、`stream_event`（文字增量、每次请求的用量）、
//! `assistant`（收齐的块）、`user`（工具结果）、`rate_limit_event`、`result`。其余一律忽略。

use kb_domain::{Block, Tokens};
use serde_json::Value;

use crate::{
    event::Status,
    local::{failure, plain, Event, Local, Parse, SERVER},
};

#[derive(Default)]
pub(crate) struct Parser {
    /// 正在收的那次请求的用量。
    used: Tokens,
    /// CLI 自己报的错误种类（挂在它合成的那条回答上），和订阅额度是不是已经拒绝。
    error: Option<String>,
    rejected: bool,
}

impl Parse for Parser {
    fn line(&mut self, line: &str) -> Vec<Event> {
        let Ok(v) = serde_json::from_str::<Value>(line) else { return Vec::new() };
        // 子代理的行（内置工具全关了，不该有）不当成这一轮的话。
        if !v["parent_tool_use_id"].is_null() {
            return Vec::new();
        }
        match v["type"].as_str() {
            Some("system") if v["subtype"] == "init" => {
                let down = v["mcp_servers"].as_array().into_iter().flatten().any(|s| s["name"] == SERVER && s["status"] == "failed");
                vec![Event::Init { session: plain(&v["session_id"]), model: plain(&v["model"]), connected: !down }]
            }
            Some("stream_event") => self.stream_event(&v["event"]).into_iter().collect(),
            Some("assistant") => {
                // 出错时 CLI 自己编一条回答（"请先登录"之类）：只记下种类，不当 AI 的话。
                if let Some(kind) = v["error"].as_str() {
                    self.error = Some(kind.into());
                    return Vec::new();
                }
                let blocks: Vec<Block> = v["message"]["content"].as_array().into_iter().flatten().filter_map(answer_block).collect();
                if blocks.is_empty() { Vec::new() } else { vec![Event::Blocks(blocks)] }
            }
            Some("user") => {
                let results: Vec<Block> = v["message"]["content"].as_array().into_iter().flatten().filter_map(result_block).collect();
                if results.is_empty() { Vec::new() } else { vec![Event::Results(results)] }
            }
            Some("rate_limit_event") => {
                self.rejected = v["rate_limit_info"]["status"] == "rejected";
                Vec::new()
            }
            Some("result") => {
                let ok = v["subtype"] == "success" && v["is_error"] != true;
                let said = if v["result"].is_string() { plain(&v["result"]) } else { v["errors"].to_string() };
                let failed = (!ok).then(|| match v["subtype"].as_str() {
                    Some("error_max_turns") => Status::ToolLimit,
                    _ => failure(Local::ClaudeCode, self.error.as_deref(), self.rejected, &said),
                });
                vec![Event::End { failed }]
            }
            _ => Vec::new(),
        }
    }
}

impl Parser {

    fn stream_event(&mut self, e: &Value) -> Option<Event> {
        match e["type"].as_str()? {
            "message_start" => {
                self.used = Tokens::default();
                crate::provider::read_usage(&e["message"]["usage"], &mut self.used);
                None
            }
            "message_delta" => {
                crate::provider::read_usage(&e["usage"], &mut self.used);
                None
            }
            "message_stop" => Some(Event::Usage(std::mem::take(&mut self.used))),
            "content_block_delta" if e["delta"]["type"] == "text_delta" => Some(Event::Delta(plain(&e["delta"]["text"]))),
            _ => None,
        }
    }
}

fn answer_block(c: &Value) -> Option<Block> {
    match c["type"].as_str()? {
        "text" => Some(Block::Text { text: plain(&c["text"]) }),
        "tool_use" => {
            let name = plain(&c["name"]);
            Some(Block::ToolUse { id: plain(&c["id"]), name: tool_name(&name), input: c["input"].to_string() })
        }
        // 思考块不存：续聊的上下文在 CLI 那边。
        _ => None,
    }
}

fn result_block(c: &Value) -> Option<Block> {
    if c["type"] != "tool_result" {
        return None;
    }
    let output = match &c["content"] {
        Value::String(s) => s.clone(),
        parts => parts.as_array().into_iter().flatten().filter_map(|p| p["text"].as_str()).collect::<Vec<_>>().join("\n"),
    };
    Some(Block::ToolResult { id: plain(&c["tool_use_id"]), output, is_error: c["is_error"] == true })
}

/// 工具名去掉前缀 `mcp__<服务器名>__`（存进消息、发给界面时和软件内 AI 的工具名一样）；不是知识库工具的原样。
fn tool_name(name: &str) -> String {
    let own = name.strip_prefix("mcp__").and_then(|n| n.strip_prefix(SERVER)).and_then(|n| n.strip_prefix("__"));
    own.unwrap_or(name).to_string()
}
