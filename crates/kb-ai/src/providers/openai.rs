//! OpenAI 兼容接口（`POST {base_url}/chat/completions`）：DeepSeek 等一类；各家的地址和模型是设置里的预设（`[model.compat.<名>]`）。
//! 发请求、时限、SSE 在 http.rs；这里只写请求体和流里的事件：`choices[0].delta` 的 `content` 是文字，
//! `reasoning_content` 是思考，`tool_calls` 按 `index` 分片到（名字一次，参数 JSON 一段段）；`usage` 在末尾那块（`stream_options.include_usage`）。
//! 思考只在这一轮有工具调用时留成 `Thinking` 块：DeepSeek 要求工具往返时把它原样带回去，别的情形带回去会被拒。
//! 模型不支持工具时接口回 4xx：同一轮不带工具再发一次，当纯聊天用。

use std::{collections::HashMap, sync::atomic::AtomicBool};

use kb_domain::{Block, Role, Tokens};
use serde_json::{json, Value};

use super::http;
use crate::{
    provider::{ModelError, ModelEvent, ModelProvider, Stop, ToolDef, TurnRequest},
    secret,
    settings::{CompatSettings, Task},
};

pub struct Compat {
    name: String,
    preset: CompatSettings,
    /// 这一个实例负责的那种任务的模型。
    model: String,
    /// 密钥在凭据管理器里的账户。
    account: &'static str,
}

impl Compat {
    pub fn new(name: &str, preset: &CompatSettings, task: Task, account: &'static str) -> Compat {
        Compat { name: name.into(), preset: preset.clone(), model: preset.model(task).into(), account }
    }

    fn is_gemini(&self) -> bool {
        self.name == "gemini" || self.preset.base_url.contains("generativelanguage.googleapis.com")
    }

    fn tools_payload(&self, tools: &[ToolDef]) -> (Value, HashMap<String, Vec<Vec<PathSeg>>>) {
        let mut unwrap_paths = HashMap::new();
        let gemini = self.is_gemini();
        let list: Vec<Value> = tools
            .iter()
            .map(|t| {
                let (v, paths) = tool(t, gemini);
                if !paths.is_empty() {
                    unwrap_paths.insert(t.name.clone(), paths);
                }
                v
            })
            .collect();
        (Value::Array(list), unwrap_paths)
    }

    fn body_with_paths(&self, req: &TurnRequest, with_tools: bool) -> (Value, HashMap<String, Vec<Vec<PathSeg>>>) {
        let mut b = json!({
            "model": self.model,
            "max_tokens": self.preset.max_output_tokens,
            "stream": true,
            "stream_options": { "include_usage": true },
            "messages": messages(&req.system, &req.history),
        });
        let paths = if with_tools {
            let (tools, paths) = self.tools_payload(&req.tools);
            b["tools"] = tools;
            paths
        } else {
            HashMap::new()
        };
        (b, paths)
    }

    /// 与 `stream` 相同，密钥由调用方给（测试不碰凭据管理器）。
    pub(crate) fn stream_with_key(&self, key: &str, req: &TurnRequest, cancel: &AtomicBool, emit: &mut dyn FnMut(ModelEvent)) -> Result<Stop, ModelError> {
        let mut sent = false;
        let first = self.once(key, req, !req.tools.is_empty(), cancel, &mut |e| {
            sent = true;
            emit(e)
        });
        match first {
            // 仅当接口明确说该模型不支持工具调用时，才降级为无工具纯聊天；其余 API 错误原样返回以便排查。
            Err(ModelError::Api(msg)) if !sent && !req.tools.is_empty() && tools_unsupported(&msg) => self.once(key, req, false, cancel, emit),
            r => r,
        }
    }

    fn once(&self, key: &str, req: &TurnRequest, with_tools: bool, cancel: &AtomicBool, emit: &mut dyn FnMut(ModelEvent)) -> Result<Stop, ModelError> {
        let url = format!("{}/chat/completions", self.preset.base_url.trim_end_matches('/'));
        let auth = format!("Bearer {key}");
        let (body, unwrap_paths) = self.body_with_paths(req, with_tools);
        let mut acc = Acc::default();
        http::post_sse(&self.preset.limits, &url, &[("authorization", &auth)], &body, cancel, &mut |data| acc.event(data, emit))?;
        acc.finish(&unwrap_paths, emit)
    }
}

impl ModelProvider for Compat {
    fn name(&self) -> &str {
        &self.name
    }

    fn model(&self) -> &str {
        &self.model
    }

    fn stream(&self, req: &TurnRequest, cancel: &AtomicBool, emit: &mut dyn FnMut(ModelEvent)) -> Result<Stop, ModelError> {
        let key = secret::get(self.account).map_err(ModelError::Api)?.ok_or(ModelError::NoKey)?;
        self.stream_with_key(&key, req, cancel, emit)
    }
}

fn tools_unsupported(msg: &str) -> bool {
    let m = msg.to_ascii_lowercase();
    let mentions_tools = m.contains("tool") || m.contains("function calling") || m.contains("functions");
    let unsupported = m.contains("not support")
        || m.contains("unsupported")
        || m.contains("does not support")
        || m.contains("not enabled")
        || m.contains("unavailable");
    mentions_tools && unsupported
}

#[derive(Clone)]
enum PathSeg {
    Key(String),
    Elem,
}

fn tool(t: &ToolDef, gemini: bool) -> (Value, Vec<Vec<PathSeg>>) {
    if !gemini {
        return (json!({ "type": "function", "function": { "name": t.name, "description": t.description, "parameters": t.schema } }), Vec::new());
    }
    let mut params = t.schema.clone();
    let mut paths = Vec::new();
    let mut cur = Vec::new();
    let omit = sanitize_gemini_schema(&mut params, &mut cur, &mut paths, true);
    let mut func = json!({ "name": t.name, "description": t.description });
    if !omit {
        func["parameters"] = params;
    }
    (json!({ "type": "function", "function": func }), paths)
}

/// 递归把 schema 清洗成 Gemini OpenAI 兼容层可接受的子集：
/// 1) 剥掉 additionalProperties、minimum 等 Gemini 不认的校验键；
/// 2) 顶层无属性对象（0 参工具）返回 true 让调用方省略 parameters；
/// 3) 嵌套的自由键值对象（无 properties）转为 string（JSON 对象字符串）并记录路径以便回包解包。
fn sanitize_gemini_schema(v: &mut Value, path: &mut Vec<PathSeg>, json_paths: &mut Vec<Vec<PathSeg>>, is_root: bool) -> bool {
    let Value::Object(m) = v else { return false };
    if m.get("type").and_then(Value::as_str) == Some("object") {
        let empty_props = m.get("properties").and_then(Value::as_object).is_none_or(serde_json::Map::is_empty);
        if empty_props {
            if is_root {
                return true;
            }
            let desc = m.get("description").and_then(Value::as_str).unwrap_or("").to_string();
            m.clear();
            m.insert("type".into(), json!("string"));
            let hint = if desc.is_empty() {
                "JSON 对象字符串".to_string()
            } else if desc.contains("JSON") {
                desc
            } else {
                format!("{desc}（请传 JSON 对象字符串）")
            };
            m.insert("description".into(), Value::String(hint));
            json_paths.push(path.clone());
            return false;
        }
    }
    m.retain(|k, _| matches!(k.as_str(), "type" | "description" | "enum" | "items" | "properties" | "required" | "nullable"));
    if let Some(Value::Object(props)) = m.get_mut("properties") {
        for (k, child) in props.iter_mut() {
            path.push(PathSeg::Key(k.clone()));
            sanitize_gemini_schema(child, path, json_paths, false);
            path.pop();
        }
    }
    if let Some(items) = m.get_mut("items") {
        path.push(PathSeg::Elem);
        sanitize_gemini_schema(items, path, json_paths, false);
        path.pop();
    }
    false
}

fn unwrap_json_objects(v: &mut Value, path: &[PathSeg]) {
    let Some((head, tail)) = path.split_first() else {
        if let Value::String(s) = v {
            let trimmed = s.trim();
            if trimmed.is_empty() {
                *v = json!({});
            } else if let Ok(parsed @ Value::Object(_)) = serde_json::from_str::<Value>(trimmed) {
                *v = parsed;
            }
        }
        return;
    };
    match (head, v) {
        (PathSeg::Key(k), Value::Object(m)) => {
            if let Some(child) = m.get_mut(k) {
                unwrap_json_objects(child, tail);
            }
        }
        (PathSeg::Elem, Value::Array(a)) => {
            for child in a.iter_mut() {
                unwrap_json_objects(child, tail);
            }
        }
        _ => {}
    }
}

/// 历史 → messages：系统提示在最前；用户消息里的工具结果各成一条 `tool` 消息（要紧跟在带 `tool_calls` 的助手消息后面），文字合成一条 `user`。
fn messages(system: &str, history: &[(Role, Vec<Block>)]) -> Vec<Value> {
    let mut out = vec![json!({ "role": "system", "content": system })];
    for (role, blocks) in history {
        if *role == Role::User {
            out.extend(blocks.iter().filter_map(|b| match b {
                Block::ToolResult { id, output, .. } => Some(json!({ "role": "tool", "tool_call_id": id, "content": output })),
                _ => None,
            }));
            out.extend(text(blocks).map(|t| json!({ "role": "user", "content": t })));
        } else {
            let thinking_raws: Vec<Value> = blocks
                .iter()
                .filter_map(|b| match b {
                    Block::Thinking { raw } => serde_json::from_str::<Value>(raw).ok(),
                    _ => None,
                })
                .collect();
            let calls: Vec<Value> = blocks
                .iter()
                .filter_map(|b| match b {
                    // 参数不是 JSON 对象就当没有参数（接口会拒绝坏 JSON）。
                    Block::ToolUse { id, name, input } => {
                        let args = serde_json::from_str::<Value>(input).ok().filter(Value::is_object).unwrap_or_else(|| json!({}));
                        let mut call = json!({ "id": id, "type": "function", "function": { "name": name, "arguments": args.to_string() } });
                        if let Some(extra) = thinking_raws.iter().find_map(|v| v.get("tool_extra_content").and_then(|m| m.get(id)).filter(|x| !x.is_null())) {
                            call["extra_content"] = extra.clone();
                        }
                        Some(call)
                    }
                    _ => None,
                })
                .collect();
            let text = text(blocks);
            if text.is_none() && calls.is_empty() {
                continue;
            }
            let mut m = json!({ "role": "assistant", "content": text.unwrap_or_default() });
            if !calls.is_empty() {
                m["tool_calls"] = Value::Array(calls);
                let thinking = thinking_raws.iter().find_map(|v| v["reasoning_content"].as_str().map(String::from));
                if let Some(r) = thinking {
                    m["reasoning_content"] = Value::String(r);
                }
            }
            out.push(m);
        }
    }
    out
}

/// 一条消息里所有文字块（白板概要、压缩摘要、随话附的选中也是文字）合成一段；没有就是 None。
fn text(blocks: &[Block]) -> Option<String> {
    let parts: Vec<&str> = blocks
        .iter()
        .filter_map(|b| match b {
            Block::Text { text } | Block::Context { text } | Block::Compact { text, .. } | Block::Picks { text, .. } => Some(text.as_str()),
            _ => None,
        })
        .collect();
    (!parts.is_empty()).then(|| parts.join("\n\n"))
}

struct Call {
    index: u64,
    id: String,
    name: String,
    args: String,
    extra_content: Option<Value>,
}

impl Call {
    fn new(index: u64) -> Self {
        Self { index, id: String::new(), name: String::new(), args: String::new(), extra_content: None }
    }
}

fn merge_json(dst: &mut Option<Value>, src: &Value) {
    if src.is_null() {
        return;
    }
    match (dst.as_mut(), src) {
        (Some(Value::Object(dm)), Value::Object(sm)) => {
            for (k, v) in sm {
                match dm.get_mut(k) {
                    Some(existing) if existing.is_object() && v.is_object() => {
                        let mut tmp = Some(existing.clone());
                        merge_json(&mut tmp, v);
                        if let Some(merged) = tmp {
                            *existing = merged;
                        }
                    }
                    _ => {
                        dm.insert(k.clone(), v.clone());
                    }
                }
            }
        }
        _ => *dst = Some(src.clone()),
    }
}

/// 一次流里累积的状态：思考、分片到的工具调用、结束原因、用量。
#[derive(Default)]
struct Acc {
    reasoning: String,
    calls: Vec<Call>,
    finish: Option<String>,
    tokens: Tokens,
}

impl Acc {
    /// 处理一个事件；返回 true = `[DONE]`。
    fn event(&mut self, data: &str, emit: &mut dyn FnMut(ModelEvent)) -> Result<bool, ModelError> {
        if data.trim() == "[DONE]" {
            return Ok(true);
        }
        let Ok(ev) = serde_json::from_str::<Value>(data) else { return Ok(false) };
        if ev["error"].is_object() {
            return Err(http::api_error(0, data));
        }
        read_usage(&ev["usage"], &mut self.tokens);
        let choice = &ev["choices"][0];
        let d = &choice["delta"];
        if let Some(t) = d["content"].as_str().filter(|t| !t.is_empty()) {
            emit(ModelEvent::Text(t.into()));
        }
        self.reasoning.push_str(d["reasoning_content"].as_str().unwrap_or(""));
        for c in d["tool_calls"].as_array().into_iter().flatten() {
            let id_piece = c["id"].as_str().unwrap_or("");
            let name_piece = c["function"]["name"].as_str().unwrap_or("");
            let at = match c.get("index").and_then(Value::as_u64) {
                Some(index) => self.calls.iter().position(|x| x.index == index).unwrap_or_else(|| {
                    self.calls.push(Call::new(index));
                    self.calls.len() - 1
                }),
                None => {
                    let new_call = self.calls.last().is_none_or(|last| !last.name.is_empty() && ((!id_piece.is_empty() && id_piece != last.id) || !name_piece.is_empty()));
                    if new_call {
                        let next = self.calls.iter().map(|x| x.index).max().map_or(0, |m| m + 1);
                        self.calls.push(Call::new(next));
                    }
                    self.calls.len() - 1
                }
            };
            let call = &mut self.calls[at];
            if !id_piece.is_empty() && call.id != id_piece {
                call.id.push_str(id_piece);
            }
            call.name.push_str(name_piece);
            call.args.push_str(c["function"]["arguments"].as_str().unwrap_or(""));
            if let Some(extra) = c.get("extra_content") {
                merge_json(&mut call.extra_content, extra);
            }
        }
        if let Some(f) = choice["finish_reason"].as_str() {
            self.finish = Some(f.into());
        }
        Ok(false)
    }

    /// 流收完：交出思考（有工具调用时）、工具调用块和用量，返回结束原因。没等到 finish_reason 就是流提前断了。
    fn finish(self, unwrap_paths: &HashMap<String, Vec<Vec<PathSeg>>>, emit: &mut dyn FnMut(ModelEvent)) -> Result<Stop, ModelError> {
        let finish = self.finish.ok_or_else(|| ModelError::Api("流提前结束".into()))?;
        let tool_use = !self.calls.is_empty();
        let mut resolved_calls = Vec::with_capacity(self.calls.len());
        let mut extra_map = serde_json::Map::new();
        for (i, c) in self.calls.into_iter().enumerate() {
            // 有的接口（Ollama）不给调用 id：用序号补一个，结果回传时对得上。参数空 = 没有参数。
            let id = if c.id.is_empty() { format!("call_{i}") } else { c.id };
            if let Some(extra) = c.extra_content {
                extra_map.insert(id.clone(), extra);
            }
            let mut input = if c.args.is_empty() { "{}".into() } else { c.args };
            if let Some(paths) = unwrap_paths.get(&c.name)
                && let Ok(mut parsed) = serde_json::from_str::<Value>(&input)
            {
                for path in paths {
                    unwrap_json_objects(&mut parsed, path);
                }
                input = parsed.to_string();
            }
            resolved_calls.push((id, c.name, input));
        }
        if tool_use && (!self.reasoning.is_empty() || !extra_map.is_empty()) {
            let mut thinking = serde_json::Map::new();
            if !self.reasoning.is_empty() {
                thinking.insert("reasoning_content".into(), Value::String(self.reasoning));
            }
            if !extra_map.is_empty() {
                thinking.insert("tool_extra_content".into(), Value::Object(extra_map));
            }
            emit(ModelEvent::Block(Block::Thinking { raw: Value::Object(thinking).to_string() }));
        }
        for (id, name, input) in resolved_calls {
            emit(ModelEvent::Block(Block::ToolUse { id, name, input }));
        }
        emit(ModelEvent::Usage(self.tokens));
        // 有的接口带工具调用时 finish_reason 写 "stop"：以有没有工具调用为准。
        Ok(match finish.as_str() {
            _ if tool_use => Stop::ToolUse,
            "length" => Stop::MaxTokens,
            "content_filter" => Stop::Refusal,
            _ => Stop::EndTurn,
        })
    }
}

/// 用量：`prompt_tokens` 含缓存命中的部分（DeepSeek 写 `prompt_cache_hit_tokens`，OpenAI 写 `prompt_tokens_details.cached_tokens`），拆开记。
fn read_usage(u: &Value, t: &mut Tokens) {
    if let Some(p) = u["prompt_tokens"].as_u64() {
        let hit = u["prompt_cache_hit_tokens"].as_u64().or(u["prompt_tokens_details"]["cached_tokens"].as_u64()).unwrap_or(0);
        (t.input, t.cache_read) = (p.saturating_sub(hit), hit);
    }
    if let Some(n) = u["completion_tokens"].as_u64() {
        t.output = n;
    }
}
