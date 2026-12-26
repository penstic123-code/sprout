//! 走 HTTP + SSE 的 provider 共用的一轮请求：发请求、分片等（取消、三个时限各管各的）、把每个 SSE 事件交给调用方。
//! 为什么在这里起一个只跑这一个请求的小异步运行时：reqwest 阻塞版的 `timeout` 同时管"等响应头"和"每次读"，
//! 两个时限分不开，也没法在等响应头时被取消打断。异步版里自己分片等（见 `wait`）。
//! 各家只写自己的请求体和事件格式（claude.rs、openai.rs）。

use std::{
    future::Future,
    sync::atomic::{AtomicBool, Ordering},
    time::{Duration, Instant},
};

use serde_json::Value;

use super::sse::Sse;
use crate::{provider::ModelError, settings::Limits};

/// 状态码 + 响应体 → 错误：401 / 403 是密钥被拒；其余取 `error.message`（Anthropic 和 OpenAI 兼容都是这个形状），没有就报状态码。
pub fn api_error(status: u16, body: &str) -> ModelError {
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

/// 等一个 future 做完，每隔 `poll` 醒来看一眼有没有取消，到 `until` 还没好就算超时。
/// 同一个 future 一直 poll 到底（只是分片等），所以醒来不丢数据；返回就是丢掉 future，连接随之断开。
async fn wait<F: Future>(fut: F, cancel: &AtomicBool, poll: Duration, until: Instant) -> Result<F::Output, ModelError> {
    let mut fut = Box::pin(fut);
    loop {
        if cancel.load(Ordering::Relaxed) {
            return Err(ModelError::Cancelled);
        }
        let left = until.saturating_duration_since(Instant::now());
        if left.is_zero() {
            return Err(ModelError::Timeout);
        }
        if let Ok(v) = tokio::time::timeout(poll.min(left), &mut fut).await {
            return Ok(v);
        }
    }
}

/// POST `body`，流式读 SSE：每个事件的 data 交给 `on_data`，它返回 true = 收尾事件到了，不再读。
/// 三个时限：`timeout_secs` 整个请求；`header_wait_secs` 发出后等响应头；`cancel_poll_secs` 等任何东西时醒来看取消。
pub fn post_sse(limits: &Limits, url: &str, headers: &[(&str, &str)], body: &Value, cancel: &AtomicBool, on_data: &mut dyn FnMut(&str) -> Result<bool, ModelError>) -> Result<(), ModelError> {
    let rt = tokio::runtime::Builder::new_current_thread().enable_all().build().map_err(|e| ModelError::Api(e.to_string()))?;
    rt.block_on(async {
        let start = Instant::now();
        let deadline = start + Duration::from_secs(limits.timeout_secs);
        let poll = Duration::from_secs(limits.cancel_poll_secs);
        let client = reqwest::Client::builder().connect_timeout(Duration::from_secs(limits.connect_timeout_secs)).build().map_err(net_error)?;
        let rq = headers.iter().fold(client.post(url).json(body), |rq, (k, v)| rq.header(*k, *v));
        let header_until = deadline.min(start + Duration::from_secs(limits.header_wait_secs));
        let mut resp = wait(rq.send(), cancel, poll, header_until).await?.map_err(net_error)?;
        let status = resp.status();
        if !status.is_success() {
            let body = wait(resp.text(), cancel, poll, deadline).await?.unwrap_or_default();
            return Err(api_error(status.as_u16(), &body));
        }

        let mut sse = Sse::default();
        loop {
            while let Some(data) = sse.next_data() {
                if on_data(&data)? {
                    return Ok(());
                }
            }
            match wait(resp.chunk(), cancel, poll, deadline).await?.map_err(|_| ModelError::Offline)? {
                Some(c) => sse.push(&c),
                None => {
                    if let Some(data) = sse.finish() {
                        on_data(&data)?;
                    }
                    return Ok(());
                }
            }
        }
    })
}
