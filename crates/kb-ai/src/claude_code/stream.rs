//! `claude -p --output-format stream-json --include-partial-messages` 一行一个 JSON，读成会话循环要的几种事件。只读不做事。
//! 认的行（录样见 stream_sample.jsonl，Claude Code 2.1.302）：`system/init`、`stream_event`（文字增量、每次请求的用量）、
//! `assistant`（收齐的块）、`user`（工具结果）、`rate_limit_event`、`result`。其余一律忽略。

use kb_domain::{Block, Tokens};
use serde_json::Value;

use crate::event::Status;

/// 本机的知识库工具在 CLI 里的名字前缀（`mcp__<服务器名>__<工具>`）；存进消息、发给界面时去掉，和软件内 AI 的工具名一样。
pub(crate) const SERVER: &str = "knowledge";
const PREFIX: &str = "mcp__knowledge__";

#[derive(Debug, PartialEq)]
pub(crate) enum Event {
    /// 开场：CLI 的会话 id（续聊用）、实际用的模型、知识库工具接上了没有。
    Init { session: String, model: String, connected: bool },
    /// 文字增量（只给界面；落库用收齐的 `Blocks`）。
    Delta(String),
    /// 一次模型请求结束时的用量。
    Usage(Tokens),
    /// 收齐的回答块：文字、工具调用。
    Blocks(Vec<Block>),
    /// 工具结果。
    Results(Vec<Block>),
    /// 最后一行。`failed` = None 是正常说完。
    End { failed: Option<Status> },
}

#[derive(Default)]
pub(crate) struct Parser {
    /// 正在收的那次请求的用量。
    used: Tokens,
    /// CLI 自己报的错误种类（挂在它合成的那条回答上），和订阅额度是不是已经拒绝。
    error: Option<String>,
    rejected: bool,
}

impl Parser {
    pub fn line(&mut self, line: &str) -> Vec<Event> {
        let Ok(v) = serde_json::from_str::<Value>(line) else { return Vec::new() };
        // 子代理的行（内置工具全关了，不该有）不当成这一轮的话。
        if !v["parent_tool_use_id"].is_null() {
            return Vec::new();
        }
        match v["type"].as_str() {
            Some("system") if v["subtype"] == "init" => {
                let down = v["mcp_servers"].as_array().into_iter().flatten().any(|s| s["name"] == SERVER && s["status"] == "failed");
                vec![Event::Init { session: text(&v["session_id"]), model: text(&v["model"]), connected: !down }]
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
                let said = if v["result"].is_string() { text(&v["result"]) } else { v["errors"].to_string() };
                let failed = (!ok).then(|| match v["subtype"].as_str() {
                    Some("error_max_turns") => Status::ToolLimit,
                    _ => failure(self.error.as_deref(), self.rejected, &said),
                });
                vec![Event::End { failed }]
            }
            _ => Vec::new(),
        }
    }

    fn stream_event(&mut self, e: &Value) -> Option<Event> {
        match e["type"].as_str()? {
            "message_start" => {
                self.used = Tokens::default();
                merge(&mut self.used, &e["message"]["usage"]);
                None
            }
            "message_delta" => {
                merge(&mut self.used, &e["usage"]);
                None
            }
            "message_stop" => Some(Event::Usage(std::mem::take(&mut self.used))),
            "content_block_delta" if e["delta"]["type"] == "text_delta" => Some(Event::Delta(text(&e["delta"]["text"]))),
            _ => None,
        }
    }
}

/// 失败归哪一类：先看 CLI 报的种类，再看它说的话。认不出的原样交给用户看。
pub(crate) fn failure(kind: Option<&str>, rejected: bool, said: &str) -> Status {
    let low = said.to_lowercase();
    let has = |words: &[&str]| words.iter().any(|w| low.contains(w));
    if kind == Some("authentication_failed") || has(&["/login", "not logged in", "invalid api key", "authentication_error", "oauth token"]) {
        Status::CliLogin
    } else if rejected || kind == Some("rate_limit") || has(&["usage limit", "hit your limit", "limit reached", "rate_limit"]) {
        Status::CliLimit
    } else {
        Status::Failed(said.chars().take(300).collect())
    }
}

fn text(v: &Value) -> String {
    v.as_str().unwrap_or_default().to_string()
}

/// 用量字段后到的盖先到的（message_delta 给的是这次请求到此为止的数）。
fn merge(t: &mut Tokens, u: &Value) {
    for (slot, key) in [(&mut t.input, "input_tokens"), (&mut t.cache_write, "cache_creation_input_tokens"), (&mut t.cache_read, "cache_read_input_tokens"), (&mut t.output, "output_tokens")] {
        if let Some(n) = u[key].as_u64() {
            *slot = n;
        }
    }
}

fn answer_block(c: &Value) -> Option<Block> {
    match c["type"].as_str()? {
        "text" => Some(Block::Text { text: text(&c["text"]) }),
        "tool_use" => {
            let name = text(&c["name"]);
            Some(Block::ToolUse { id: text(&c["id"]), name: name.strip_prefix(PREFIX).map_or(name.clone(), String::from), input: c["input"].to_string() })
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
    Some(Block::ToolResult { id: text(&c["tool_use_id"]), output, is_error: c["is_error"] == true })
}
