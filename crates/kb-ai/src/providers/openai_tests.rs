//! OpenAI 兼容接口的测试：本地起假服务（std TcpListener）按顺序回罐头 SSE，经预设的 base_url 注入，不碰真接口。
//! 覆盖：流式文字 + 工具调用往返（参数分片、思考带回去）、模型不认工具时降级成纯聊天。

use std::{
    io::{Read, Write},
    net::TcpListener,
    sync::{atomic::AtomicBool, mpsc},
    thread,
};

use kb_domain::{Block, Role};
use serde_json::{json, Value};

use super::openai::Compat;
use crate::{
    provider::{ModelError, ModelEvent, Stop, ToolDef, TurnRequest},
    settings::{Settings, Task},
};

/// 假服务：每个连接读完一个请求（把请求体送进通道），回 `replies` 里下一份（状态码, 响应体）。
fn serve(replies: Vec<(u16, String)>) -> (String, mpsc::Receiver<Value>) {
    let l = TcpListener::bind("127.0.0.1:0").unwrap();
    let url = format!("http://{}", l.local_addr().unwrap());
    let (tx, rx) = mpsc::channel();
    thread::spawn(move || {
        for (status, body) in replies {
            let Ok((mut s, _)) = l.accept() else { return };
            let mut raw = Vec::new();
            let mut buf = [0u8; 4096];
            let (head, len) = loop {
                let n = s.read(&mut buf).unwrap();
                raw.extend_from_slice(&buf[..n]);
                let text = String::from_utf8_lossy(&raw).to_string();
                if let Some(at) = text.find("\r\n\r\n") {
                    let len = text[..at].to_lowercase().split("content-length:").nth(1).and_then(|r| r.split("\r\n").next()).and_then(|v| v.trim().parse::<usize>().ok()).unwrap_or(0);
                    break (at + 4, len);
                }
            };
            while raw.len() < head + len {
                let n = s.read(&mut buf).unwrap();
                raw.extend_from_slice(&buf[..n]);
            }
            tx.send(serde_json::from_slice(&raw[head..head + len]).unwrap()).unwrap();
            let ct = if status == 200 { "text/event-stream" } else { "application/json" };
            let _ = s.write_all(format!("HTTP/1.1 {status} X\r\ncontent-type: {ct}\r\nconnection: close\r\n\r\n{body}").as_bytes());
        }
    });
    (url, rx)
}

fn sse(chunks: &[Value]) -> String {
    chunks.iter().map(|c| format!("data: {c}\n\n")).chain(["data: [DONE]\n\n".to_string()]).collect()
}

fn compat(url: String) -> Compat {
    let s = Settings::load(None).unwrap();
    let mut preset = s.compat["deepseek"].clone();
    preset.base_url = url;
    Compat::new("deepseek", &preset, Task::Chat, "unused")
}

fn tools() -> Vec<ToolDef> {
    vec![ToolDef { name: "search".into(), description: "查".into(), schema: json!({ "type": "object" }) }]
}

fn run(c: &Compat, req: &TurnRequest) -> (Result<Stop, ModelError>, Vec<ModelEvent>) {
    let mut got = vec![];
    let r = c.stream_with_key("k", req, &AtomicBool::new(false), &mut |e| got.push(e));
    (r, got)
}

#[test]
fn tool_call_round_trip() {
    let first = sse(&[
        json!({ "choices": [{ "delta": { "reasoning_content": "想" } }] }),
        json!({ "choices": [{ "delta": { "content": "好，" } }] }),
        json!({ "choices": [{ "delta": { "tool_calls": [{ "index": 0, "id": "c1", "function": { "name": "search", "arguments": "{\"q\":" } }] } }] }),
        json!({ "choices": [{ "delta": { "tool_calls": [{ "index": 0, "function": { "arguments": "\"x\"}" } }] }, "finish_reason": "tool_calls" }] }),
        json!({ "choices": [], "usage": { "prompt_tokens": 10, "prompt_cache_hit_tokens": 4, "completion_tokens": 3 } }),
    ]);
    let second = sse(&[json!({ "choices": [{ "delta": { "content": "找到了" }, "finish_reason": "stop" }] })]);
    let (url, bodies) = serve(vec![(200, first), (200, second)]);
    let c = compat(url);

    let mut req = TurnRequest { system: "系统".into(), tools: tools(), history: vec![(Role::User, vec![Block::Text { text: "查 x".into() }])] };
    let (stop, events) = run(&c, &req);
    assert_eq!(stop, Ok(Stop::ToolUse));
    let b1 = bodies.recv().unwrap();
    assert_eq!(b1["tools"][0]["function"]["name"], "search");
    assert_eq!(b1["stream"], true);
    let tokens = kb_domain::Tokens { input: 6, cache_write: 0, cache_read: 4, output: 3 };
    let tool_use = Block::ToolUse { id: "c1".into(), name: "search".into(), input: "{\"q\":\"x\"}".into() };
    assert_eq!(events[0], ModelEvent::Text("好，".into()));
    let ModelEvent::Block(thinking @ Block::Thinking { .. }) = events[1].clone() else { panic!("要有思考块") };
    assert_eq!(events[2], ModelEvent::Block(tool_use.clone()));
    assert_eq!(events[3], ModelEvent::Usage(tokens));

    // 第二轮：带上助手的工具调用（连思考）和工具结果。
    req.history.push((Role::Assistant, vec![Block::Text { text: "好，".into() }, thinking, tool_use]));
    req.history.push((Role::User, vec![Block::ToolResult { id: "c1".into(), output: "结果".into(), is_error: false }]));
    let (stop, events) = run(&c, &req);
    assert_eq!(stop, Ok(Stop::EndTurn));
    assert_eq!(events[0], ModelEvent::Text("找到了".into()));
    let m = bodies.recv().unwrap()["messages"].clone();
    let roles: Vec<&str> = m.as_array().unwrap().iter().map(|x| x["role"].as_str().unwrap()).collect();
    assert_eq!(roles, ["system", "user", "assistant", "tool"]);
    assert_eq!(m[2]["tool_calls"][0]["function"]["arguments"], "{\"q\":\"x\"}");
    assert_eq!(m[2]["reasoning_content"], "想");
    assert_eq!((m[3]["tool_call_id"].as_str(), m[3]["content"].as_str()), (Some("c1"), Some("结果")));
}

#[test]
fn model_without_tools_falls_back_to_plain_chat() {
    let refused = json!({ "error": { "message": "tools not supported" } }).to_string();
    let plain = sse(&[json!({ "choices": [{ "delta": { "content": "你好" }, "finish_reason": "stop" }] })]);
    let (url, bodies) = serve(vec![(400, refused), (200, plain)]);
    let req = TurnRequest { system: String::new(), tools: tools(), history: vec![(Role::User, vec![Block::Text { text: "嗨".into() }])] };
    let (stop, events) = run(&compat(url), &req);
    assert_eq!((stop, events[0].clone()), (Ok(Stop::EndTurn), ModelEvent::Text("你好".into())));
    assert!(bodies.recv().unwrap().get("tools").is_some());
    assert!(bodies.recv().unwrap().get("tools").is_none());
}

fn gemini(url: String) -> Compat {
    let s = Settings::load(None).unwrap();
    let mut preset = s.compat["gemini"].clone();
    preset.base_url = url;
    Compat::new("gemini", &preset, Task::Chat, "unused")
}

fn assert_gemini_schema_valid(v: &Value, path: &str) {
    if let Some(m) = v.as_object() {
        assert!(!m.contains_key("additionalProperties"), "{path} 不应含 additionalProperties");
        assert!(!m.contains_key("minimum"), "{path} 不应含 minimum");
        assert!(!m.contains_key("maximum"), "{path} 不应含 maximum");
        if m.get("type").and_then(Value::as_str) == Some("object") {
            let props = m.get("properties").and_then(Value::as_object).expect(&format!("{path} object 缺少 properties"));
            assert!(!props.is_empty(), "{path} object properties 不能为空");
        }
        for (k, child) in m {
            assert_gemini_schema_valid(child, &format!("{path}.{k}"));
        }
    } else if let Some(a) = v.as_array() {
        for (i, child) in a.iter().enumerate() {
            assert_gemini_schema_valid(child, &format!("{path}[{i}]"));
        }
    }
}

#[test]
fn gemini_schema_sanitizes_free_objects_and_unwraps_batch_args() {
    let s = Settings::load(None).unwrap();
    let all_tools = crate::tools::defs(&s.ai).unwrap();
    let reply = sse(&[
        json!({ "choices": [{ "delta": { "tool_calls": [{ "id": "g1", "function": { "name": "batch", "arguments": "{\"commands\":[{\"name\":\"create\",\"args\":\"{\\\"title\\\":\\\"新卡\\\"}\"}]}" } }] }, "finish_reason": "tool_calls" }] }),
        json!({ "choices": [], "usage": { "prompt_tokens": 5, "completion_tokens": 2 } }),
    ]);
    let (url, bodies) = serve(vec![(200, reply)]);
    let req = TurnRequest { system: "系统".into(), tools: all_tools, history: vec![(Role::User, vec![Block::Text { text: "建卡".into() }])] };
    let (stop, events) = run(&gemini(url), &req);
    assert_eq!(stop, Ok(Stop::ToolUse));

    let sent = bodies.recv().unwrap();
    let sent_tools = sent["tools"].as_array().unwrap();
    for t in sent_tools {
        let name = t["function"]["name"].as_str().unwrap();
        if let Some(params) = t["function"].get("parameters") {
            assert_gemini_schema_valid(params, name);
        }
    }
    let organize = sent_tools.iter().find(|t| t["function"]["name"] == "organize").unwrap();
    assert!(organize["function"].get("parameters").is_none(), "0 参数工具在 Gemini 下应省略 parameters");

    let batch = sent_tools.iter().find(|t| t["function"]["name"] == "batch").unwrap();
    assert_eq!(batch["function"]["parameters"]["properties"]["commands"]["items"]["properties"]["args"]["type"], "string");

    let ModelEvent::Block(Block::ToolUse { name, input, .. }) = events.iter().find(|e| matches!(e, ModelEvent::Block(Block::ToolUse { .. }))).unwrap() else {
        panic!("应产出 ToolUse")
    };
    assert_eq!(name, "batch");
    let parsed: Value = serde_json::from_str(input).unwrap();
    assert_eq!(parsed["commands"][0]["args"], json!({ "title": "新卡" }));
}

#[test]
fn non_tool_api_error_is_returned_without_stripping_tools() {
    let bad = json!({ "error": { "message": "Invalid JSON payload received" } }).to_string();
    let (url, bodies) = serve(vec![(400, bad)]);
    let req = TurnRequest { system: String::new(), tools: tools(), history: vec![(Role::User, vec![Block::Text { text: "嗨".into() }])] };
    let (stop, _) = run(&gemini(url), &req);
    assert_eq!(stop, Err(ModelError::Api("Invalid JSON payload received".into())));
    assert!(bodies.recv().unwrap().get("tools").is_some());
    assert!(bodies.try_recv().is_err(), "非工具不支持错误不得降级重试");
}

#[test]
fn streaming_multi_tool_calls_without_index_splits_cleanly() {
    let reply = sse(&[
        json!({ "choices": [{ "delta": { "tool_calls": [{ "id": "c1", "function": { "name": "search", "arguments": "{\"q\":" } }] } }] }),
        json!({ "choices": [{ "delta": { "tool_calls": [{ "function": { "arguments": "\"rust\"}" } }] } }] }),
        json!({ "choices": [{ "delta": { "tool_calls": [{ "id": "c2", "function": { "name": "read", "arguments": "{\"node\":\"#1\"}" } }] }, "finish_reason": "tool_calls" }] }),
    ]);
    let (url, _bodies) = serve(vec![(200, reply)]);
    let req = TurnRequest { system: String::new(), tools: tools(), history: vec![(Role::User, vec![Block::Text { text: "查并读".into() }])] };
    let (stop, events) = run(&gemini(url), &req);
    assert_eq!(stop, Ok(Stop::ToolUse));
    let tool_uses: Vec<_> = events
        .into_iter()
        .filter_map(|e| match e {
            ModelEvent::Block(Block::ToolUse { id, name, input }) => Some((id, name, input)),
            _ => None,
        })
        .collect();
    assert_eq!(
        tool_uses,
        vec![
            ("c1".into(), "search".into(), "{\"q\":\"rust\"}".into()),
            ("c2".into(), "read".into(), "{\"node\":\"#1\"}".into()),
        ]
    );
}

#[test]
fn gemini_extra_content_thought_signature_round_trips() {
    let first = sse(&[
        json!({
            "choices": [{
                "delta": {
                    "tool_calls": [
                        {
                            "id": "call_a",
                            "function": { "name": "search", "arguments": "{\"q\":\"a\"}" },
                            "extra_content": { "google": { "thought_signature": "sig_alpha" } }
                        },
                        {
                            "id": "call_b",
                            "function": { "name": "search", "arguments": "{\"q\":\"b\"}" },
                            "extra_content": { "google": { "thought_signature": "sig_beta" } }
                        }
                    ]
                },
                "finish_reason": "tool_calls"
            }]
        }),
        json!({ "choices": [], "usage": { "prompt_tokens": 8, "completion_tokens": 4 } }),
    ]);
    let second = sse(&[json!({ "choices": [{ "delta": { "content": "完成" }, "finish_reason": "stop" }] })]);
    let (url, bodies) = serve(vec![(200, first), (200, second)]);
    let c = gemini(url);

    let mut req = TurnRequest { system: "系统".into(), tools: tools(), history: vec![(Role::User, vec![Block::Text { text: "搜两下".into() }])] };
    let (stop, events) = run(&c, &req);
    assert_eq!(stop, Ok(Stop::ToolUse));
    let _ = bodies.recv().unwrap();

    let blocks: Vec<Block> = events
        .into_iter()
        .filter_map(|e| match e {
            ModelEvent::Block(b) => Some(b),
            _ => None,
        })
        .collect();
    assert!(matches!(&blocks[0], Block::Thinking { .. }), "应生成保存 extra_content 的 Thinking 块");
    assert_eq!(blocks.len(), 3);

    req.history.push((Role::Assistant, blocks));
    req.history.push((
        Role::User,
        vec![
            Block::ToolResult { id: "call_a".into(), output: "r1".into(), is_error: false },
            Block::ToolResult { id: "call_b".into(), output: "r2".into(), is_error: false },
        ],
    ));
    let (stop, events) = run(&c, &req);
    assert_eq!(stop, Ok(Stop::EndTurn));
    assert_eq!(events[0], ModelEvent::Text("完成".into()));

    let m = bodies.recv().unwrap()["messages"].clone();
    assert_eq!(m[2]["tool_calls"][0]["id"], "call_a");
    assert_eq!(m[2]["tool_calls"][0]["extra_content"], json!({ "google": { "thought_signature": "sig_alpha" } }));
    assert_eq!(m[2]["tool_calls"][1]["id"], "call_b");
    assert_eq!(m[2]["tool_calls"][1]["extra_content"], json!({ "google": { "thought_signature": "sig_beta" } }));
    assert!(m[2].get("reasoning_content").is_none());
}
