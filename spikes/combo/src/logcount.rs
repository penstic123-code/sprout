//! 极简日志：打印警告和错误，并数一数 wgpu 报了多少。
//! DX12 调试层和 Vulkan 校验层的消息都经 log 输出，数它们就是 8.1 的"没有校验错误"。

use std::sync::atomic::{AtomicUsize, Ordering};

static ERRORS: AtomicUsize = AtomicUsize::new(0);
static WARNINGS: AtomicUsize = AtomicUsize::new(0);

struct Counter;

impl log::Log for Counter {
    fn enabled(&self, m: &log::Metadata) -> bool {
        m.level() <= log::Level::Warn
    }

    fn log(&self, r: &log::Record) {
        if !self.enabled(r.metadata()) {
            return;
        }
        if r.target().starts_with("wgpu") || r.target().starts_with("naga") {
            let c = if r.level() == log::Level::Error { &ERRORS } else { &WARNINGS };
            c.fetch_add(1, Ordering::Relaxed);
        }
        eprintln!("[{}] {}: {}", r.level(), r.target(), r.args());
    }

    fn flush(&self) {}
}

pub fn init() {
    let _ = log::set_logger(&Counter).map(|()| log::set_max_level(log::LevelFilter::Warn));
}

/// (错误数, 警告数)，只算 wgpu / naga 的。
pub fn counts() -> (usize, usize) {
    (ERRORS.load(Ordering::Relaxed), WARNINGS.load(Ordering::Relaxed))
}
