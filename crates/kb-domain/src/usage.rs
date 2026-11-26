//! 模型用量（design/tokens.md 第 7 节）：每次请求结束记一行，用来量省 token 的效果。
//! 不进操作日志、不进快照，丢了就丢了（不可重建）。

use crate::Id;

/// 一次请求的 token 数，字段对应 Messages API 的 usage：
/// `input` = 最后一个缓存断点之后按全价算的输入，`cache_write` / `cache_read` = 写入 / 读取缓存的输入，`output` = 输出。
/// 总输入 = 三项输入相加。
#[derive(Clone, Copy, Default, PartialEq, Eq, Debug)]
pub struct Tokens {
    pub input: u64,
    pub cache_write: u64,
    pub cache_read: u64,
    pub output: u64,
}

/// 用量表的一行；时间由写入方盖（kb-store 写入时取当时的 UTC）。
#[derive(Clone, PartialEq, Debug)]
pub struct Usage {
    pub session: Id,
    /// 哪种活（聊天、整理……），汇总时按它分组。
    pub task: String,
    pub model: String,
    pub tokens: Tokens,
}

/// 一天里一种活、一个模型的用量合计（`Store::usage_days`）：个人页按天的柱、`usage_days` 命令都读它。
/// day 是本机日期 `YYYY-MM-DD`（库里存的是 UTC，按本机时区折成天，和"今天"同一个口径）。
#[derive(Clone, PartialEq, Debug)]
pub struct UsageDay {
    pub day: String,
    pub task: String,
    pub model: String,
    pub requests: u64,
    pub tokens: Tokens,
}
