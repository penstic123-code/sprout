//! 现在的 Unix 秒（复习排期）和本机日期（"今天"）。命令层只有这一处读时钟。

use std::time::{SystemTime, UNIX_EPOCH};

pub fn now() -> i64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| d.as_secs() as i64)
}

/// 本机时区的今天，`YYYY-MM-DD`；查询的规则里不读时钟，由命令传进去。
pub fn today() -> String {
    chrono::Local::now().format("%Y-%m-%d").to_string()
}
