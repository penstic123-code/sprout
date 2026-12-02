//! `codex exec --json` 一行一个 JSON，读成会话循环要的几种事件（local/stream.rs）。只读不做事。
//! 认的行（录样见 stream_sample.jsonl，codex-cli 0.169.0）：`thread.started`（会话 id）、`item.started` / `item.completed`
//! 里的 `mcp_tool_call`（知识库工具的调用和结果）和 `agent_message`（一段说完的话；exec 不分段吐字）、`turn.completed`（这一轮的用量）、
//! `turn.failed`、`error`。其余（思考摘要、待办……）一律忽略。

use std::time::{SystemTime, UNIX_EPOCH};

use kb_domain::{Block, Tokens};
use serde_json::Value;

use crate::local::{failure, Event, Local, Parse, SERVER};

pub(crate) struct Parser {
    /// 调用 id 的前缀：Codex 的 item id（item_0、item_1……）每轮从头数，续聊时会和历史里的重名；
    /// 换回 API 接法时接口要求调用 id 互不相同，所以每轮加一个不同的前缀。
    prefix: String,
    /// 已经发过"开始调用"的 item（完成时不再重发）。
    started: Vec<String>,
    /// 最近一条 `error` 行说的话（`turn.failed` 没带原因时用它）。
    error: Option<String>,
}

impl Default for Parser {
    fn default() -> Self {
        let nanos = SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| d.as_nanos());
        Parser { prefix: format!("cx{nanos:x}_"), started: Vec::new(), error: None }
    }
}

impl Parse for Parser {
    fn line(&mut self, line: &str) -> Vec<Event> {
        let Ok(v) = serde_json::from_str::<Value>(line) else { return Vec::new() };
        match v["type"].as_str() {
            // Codex 不在流里报模型，也不报知识库工具接没接上（接不上时工具表里就没有，模型照常回话）。
            Some("thread.started") => vec![Event::Init { session: text(&v["thread_id"]), model: String::new(), connected: true }],
            Some("item.started") => self.call(&v["item"]).into_iter().collect(),
            Some("item.completed") => {
                let item = &v["item"];
                match item["type"].as_str() {
                    Some("agent_message") => {
                        let t = text(&item["text"]);
                        if t.is_empty() { Vec::new() } else { vec![Event::Delta(t.clone()), Event::Blocks(vec![Block::Text { text: t }])] }
                    }
                    Some("mcp_tool_call") if item["server"] == SERVER => self.call(item).into_iter().chain([Event::Results(vec![self.result(item)])]).collect(),
                    _ => Vec::new(),
                }
            }
            Some("turn.completed") => vec![Event::Usage(tokens(&v["usage"])), Event::End { failed: None }],
            Some("turn.failed") => {
                let said = v["error"]["message"].as_str().map(String::from).or_else(|| self.error.clone()).unwrap_or_default();
                vec![Event::End { failed: Some(failure(Local::Codex, None, false, &said)) }]
            }
            Some("error") => {
                self.error = Some(text(&v["message"]));
                Vec::new()
            }
            _ => Vec::new(),
        }
    }
}

impl Parser {
    /// 一次知识库工具调用开始：第一次见到这个 item 时发调用块。
    fn call(&mut self, item: &Value) -> Option<Event> {
        let id = text(&item["id"]);
        if item["type"] != "mcp_tool_call" || item["server"] != SERVER || self.started.contains(&id) {
            return None;
        }
        self.started.push(id.clone());
        let input = if item["arguments"].is_null() { "{}".into() } else { item["arguments"].to_string() };
        Some(Event::Blocks(vec![Block::ToolUse { id: format!("{}{id}", self.prefix), name: text(&item["tool"]), input }]))
    }

    fn result(&self, item: &Value) -> Block {
        let failed = item["status"] == "failed" || !item["error"].is_null();
        let output = if failed {
            text(&item["error"]["message"])
        } else {
            item["result"]["content"].as_array().into_iter().flatten().filter_map(|p| p["text"].as_str()).collect::<Vec<_>>().join("\n")
        };
        Block::ToolResult { id: format!("{}{}", self.prefix, text(&item["id"])), output, is_error: failed }
    }
}

fn text(v: &Value) -> String {
    v.as_str().unwrap_or_default().to_string()
}

/// Codex 报的是这一轮的合计；输入里含缓存读到的部分，拆开记（和 Claude 那边的口径一样：input 只算没命中缓存的）。
fn tokens(u: &Value) -> Tokens {
    let n = |k: &str| u[k].as_u64().unwrap_or(0);
    let cached = n("cached_input_tokens");
    Tokens { input: n("input_tokens").saturating_sub(cached), cache_write: n("cache_write_input_tokens"), cache_read: cached, output: n("output_tokens") }
}
