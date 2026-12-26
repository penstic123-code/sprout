//! 流式时限的测试：本地起一个慢吞吞的假服务器（std TcpListener），经设置里的 base_url 注入，不碰真接口。
//! 验证三个时限各管各的：总时限、等响应头、取消醒来间隔；用量从 message_start / message_delta 读出。

use std::{
    io::{Read, Write},
    net::TcpListener,
    sync::atomic::{AtomicBool, Ordering},
    thread,
    time::{Duration, Instant},
};

use kb_domain::Tokens;

use super::claude::Claude;
use crate::{
    provider::{ModelError, ModelEvent, TurnRequest},
    settings::Settings,
};

const START: &str = r#"{"type":"content_block_start","index":0,"content_block":{"type":"text","text":""}}"#;
const END: &[&str] = &[
    r#"{"type":"content_block_stop","index":0}"#,
    r#"{"type":"message_delta","delta":{"stop_reason":"end_turn"}}"#,
    r#"{"type":"message_stop"}"#,
];

fn delta(i: usize) -> String {
    format!(r#"{{"type":"content_block_delta","index":0,"delta":{{"type":"text_delta","text":"字{i}"}}}}"#)
}

/// 服务器：读完请求，等 `header_delay` 秒回响应头，再每 `gap` 秒发一个文字事件，共 `n` 个，最后收尾事件。
/// 客户端断开后写会失败，线程自然结束。返回 base_url。
fn serve(header_delay: u64, gap: u64, n: usize) -> String {
    let l = TcpListener::bind("127.0.0.1:0").unwrap();
    let url = format!("http://{}", l.local_addr().unwrap());
    thread::spawn(move || {
        let Ok((mut s, _)) = l.accept() else { return };
        let mut buf = [0u8; 65536];
        let _ = s.read(&mut buf); // 请求很小，一次读完头和体
        thread::sleep(Duration::from_secs(header_delay));
        let sse = |d: &str| format!("event: x\ndata: {d}\n\n");
        let mut put = |t: &str| s.write_all(t.as_bytes()).and_then(|_| s.flush()).is_ok();
        if !put("HTTP/1.1 200 OK\r\ncontent-type: text/event-stream\r\nconnection: close\r\n\r\n") || !put(&sse(START)) {
            return;
        }
        for i in 0..n {
            thread::sleep(Duration::from_secs(gap));
            if !put(&sse(&delta(i))) {
                return;
            }
        }
        for d in END {
            if !put(&sse(d)) {
                return;
            }
        }
    });
    url
}

fn claude(url: String, timeout: u64, header_wait: u64, poll: u64) -> Claude {
    let all = Settings::load(None).unwrap();
    let (mut c, task) = (all.claude.conn.clone(), all.claude.task.chat.clone());
    c.base_url = url;
    c.limits.timeout_secs = timeout;
    c.limits.header_wait_secs = header_wait;
    c.limits.cancel_poll_secs = poll;
    Claude::new(c, task, all.ai.cache.ttl)
}

fn req() -> TurnRequest {
    TurnRequest { system: String::new(), tools: vec![], history: vec![] }
}

#[test]
fn cancel_stops_within_poll() {
    for header_delay in [30, 0] {
        // 一次取消在等响应头时，一次在流中途；都应在 cancel_poll_secs（2 秒）内返回。
        let c = claude(serve(header_delay, 4, 10), 60, 60, 2);
        let cancel = AtomicBool::new(false);
        let mut at = None;
        let r = thread::scope(|sc| {
            sc.spawn(|| {
                thread::sleep(Duration::from_secs(6));
                at = Some(Instant::now());
                cancel.store(true, Ordering::Relaxed);
            });
            c.stream_with_key("k", &req(), &cancel, &mut |_| {})
        });
        assert_eq!(r, Err(ModelError::Cancelled));
        assert!(at.unwrap().elapsed() < Duration::from_millis(2500), "取消后 {:?} 才返回", at.unwrap().elapsed());
    }
}

#[test]
fn total_timeout_ends_stream() {
    // 流要 5+40 秒，总时限 9 秒：应在 9 秒左右以 Timeout 结束，而不是被每次读的醒来间隔提前掐断。
    let c = claude(serve(1, 4, 10), 9, 5, 1);
    let t = Instant::now();
    let r = c.stream_with_key("k", &req(), &AtomicBool::new(false), &mut |_| {});
    assert_eq!(r, Err(ModelError::Timeout));
    let took = t.elapsed();
    assert!(took >= Duration::from_secs(8) && took < Duration::from_millis(10500), "用了 {took:?}");
}

#[test]
fn header_wait_ends_request() {
    // 服务器 20 秒才回头，等头时限 3 秒：3 秒左右 Timeout。
    let c = claude(serve(20, 1, 1), 60, 3, 1);
    let t = Instant::now();
    let r = c.stream_with_key("k", &req(), &AtomicBool::new(false), &mut |_| {});
    assert_eq!(r, Err(ModelError::Timeout));
    assert!(t.elapsed() < Duration::from_millis(4500), "用了 {:?}", t.elapsed());
}

/// 服务器：收下一个完整请求（按 content-length 读完请求体）交给返回的通道，再一口气回 `events`。
fn record(events: Vec<String>) -> (String, std::sync::mpsc::Receiver<String>) {
    let l = TcpListener::bind("127.0.0.1:0").unwrap();
    let url = format!("http://{}", l.local_addr().unwrap());
    let (tx, rx) = std::sync::mpsc::channel();
    thread::spawn(move || {
        let Ok((mut s, _)) = l.accept() else { return };
        let mut got = Vec::new();
        let mut buf = [0u8; 65536];
        let body = loop {
            let n = s.read(&mut buf).unwrap();
            got.extend_from_slice(&buf[..n]);
            let text = String::from_utf8_lossy(&got).to_string();
            let Some(at) = text.find("\r\n\r\n") else { continue };
            let len = text[..at].lines().find_map(|l| l.to_ascii_lowercase().strip_prefix("content-length:").map(|v| v.trim().parse::<usize>().unwrap())).unwrap_or(0);
            if got.len() >= at + 4 + len {
                break String::from_utf8(got[at + 4..at + 4 + len].to_vec()).unwrap();
            }
        };
        tx.send(body).unwrap();
        let mut out = String::from("HTTP/1.1 200 OK\r\ncontent-type: text/event-stream\r\nconnection: close\r\n\r\n");
        for e in events {
            out += &format!("data: {e}\n\n");
        }
        let _ = s.write_all(out.as_bytes());
    });
    (url, rx)
}

#[test]
fn usage_comes_from_start_and_delta() {
    let events = vec![
        r#"{"type":"message_start","message":{"usage":{"input_tokens":12,"cache_creation_input_tokens":300,"cache_read_input_tokens":4000,"output_tokens":1}}}"#.to_string(),
        START.to_string(),
        r#"{"type":"content_block_stop","index":0}"#.to_string(),
        r#"{"type":"message_delta","delta":{"stop_reason":"end_turn"},"usage":{"output_tokens":55}}"#.to_string(),
        r#"{"type":"message_stop"}"#.to_string(),
    ];
    let (url, _body) = record(events);
    let mut got = Vec::new();
    claude(url, 30, 10, 1).stream_with_key("k", &req(), &AtomicBool::new(false), &mut |e| got.push(e)).unwrap();
    assert_eq!(got.last(), Some(&ModelEvent::Usage(Tokens { input: 12, cache_write: 300, cache_read: 4000, output: 55 })));
}

#[test]
fn body_has_two_breakpoints_and_context_as_text() {
    use kb_domain::{Block, Role};
    let c = claude("http://unused".into(), 30, 10, 1);
    let user = vec![Block::Context { text: "白板（完整）\n当前白板：没有活跃白板。".into() }, Block::Text { text: "你好".into() }];
    let req = TurnRequest { system: "静态提示".into(), tools: vec![], history: vec![(Role::User, user)] };
    let b = c.body(&req);
    let ttl = serde_json::json!({ "type": "ephemeral", "ttl": "5m" });
    // 断点 A：system 只有一块静态提示，挂在它上面；断点 B：顶层自动断点。别处没有。
    assert_eq!(b["system"], serde_json::json!([{ "type": "text", "text": "静态提示", "cache_control": ttl }]));
    assert_eq!(b["cache_control"], ttl);
    assert_eq!(b.to_string().matches("cache_control").count(), 2);
    // 白板概要排在用户原话前面，作为普通文字块发出去。
    let content = &b["messages"][0]["content"];
    assert_eq!(content[0]["text"], "白板（完整）\n当前白板：没有活跃白板。");
    assert_eq!(content[1]["text"], "你好");
    // 同一个请求两次序列化逐字节相同（缓存按前缀字节命中）。
    assert_eq!(b.to_string(), c.body(&req).to_string());
}
