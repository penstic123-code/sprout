//! 流式时限的测试：本地起一个慢吞吞的假服务器（std TcpListener），经设置里的 base_url 注入，不碰真接口。
//! 验证三个时限各管各的：总时限、等响应头、取消醒来间隔；以及真实的慢流（首字前等好几秒、每 4 秒一个事件）不被掐断。

use std::{
    io::{Read, Write},
    net::TcpListener,
    sync::atomic::{AtomicBool, Ordering},
    thread,
    time::{Duration, Instant},
};

use super::claude::Claude;
use crate::{
    provider::{ModelError, ModelEvent, Stop, TurnRequest},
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
    let mut c = Settings::load(None).unwrap().claude;
    c.base_url = url;
    c.timeout_secs = timeout;
    c.header_wait_secs = header_wait;
    c.cancel_poll_secs = poll;
    Claude::new(c)
}

fn req() -> TurnRequest {
    TurnRequest { system: vec![], tools: vec![], history: vec![] }
}

#[test]
fn slow_stream_completes() {
    // 5 秒后才回头，之后每 4 秒一个事件、共 4 个（到 21 秒左右）；每次醒来间隔 1 秒，总时限 60。
    let c = claude(serve(5, 4, 4), 60, 30, 1);
    let mut text = String::new();
    let r = c.stream_with_key("k", &req(), &AtomicBool::new(false), &mut |e| {
        if let ModelEvent::Text(t) = e {
            text.push_str(&t)
        }
    });
    assert_eq!(r, Ok(Stop::EndTurn));
    assert_eq!(text, "字0字1字2字3");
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
