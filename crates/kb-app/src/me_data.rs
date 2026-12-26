//! 设置页里的统计摘要（`note_stats`、`usage_days`）：把命令层返回的统计和按日用量读成设置页要的数。
//! 读不到的字段当 0：命令失败时页面照样画出 `0`，不报错（失败已在命令线程打日志）。

use serde_json::Value;

/// AI 一种活本月的合计。
#[derive(Default)]
pub struct TaskSum {
    pub requests: u64,
    pub cost: f64,
}

#[derive(Default)]
pub struct MeData {
    pub total: u64,
    pub month: u64,
    pub streak: u64,
    /// 本月 [对话, 整理] 的合计。
    pub tasks: [TaskSum; 2],
}

/// 用量表里的活归到两种：每日整理是 routine，其余（chat、hard）都是对话。
fn kind(task: &str) -> usize {
    usize::from(task == "routine")
}

impl MeData {
    pub fn read(notes: &Value, usage: &Value) -> MeData {
        let n = |v: &Value| v.as_u64().unwrap_or(0);
        let today = notes["today"].as_str().unwrap_or_default();
        let tasks = month_usage(today, usage);
        MeData {
            total: n(&notes["total"]),
            month: n(&notes["month"]),
            streak: n(&notes["streak"]),
            tasks,
        }
    }

    /// 本月总花费。
    pub fn month_cost(&self) -> f64 {
        self.tasks.iter().map(|t| t.cost).sum()
    }
}

/// 本月两种活的合计（chrono 只在这里核对是不是本月）。
fn month_usage(today: &str, usage: &Value) -> [TaskSum; 2] {
    let Ok(date) = chrono::NaiveDate::parse_from_str(today, "%Y-%m-%d") else { return Default::default() };
    use chrono::Datelike;
    let mut tasks: [TaskSum; 2] = Default::default();
    for u in usage["days"].as_array().into_iter().flatten() {
        let Some(day) = u["day"].as_str().and_then(|d| chrono::NaiveDate::parse_from_str(d, "%Y-%m-%d").ok()) else { continue };
        if day.year() != date.year() || day.month() != date.month() {
            continue;
        }
        let k = kind(u["task"].as_str().unwrap_or_default());
        let t = &mut tasks[k];
        t.requests += u["requests"].as_u64().unwrap_or(0);
        t.cost += u["cost"].as_f64().unwrap_or(0.0);
    }
    tasks
}

/// 千位分隔：1,284。
pub fn thousands(n: u64) -> String {
    let s = n.to_string();
    let mut out = String::new();
    for (i, c) in s.chars().enumerate() {
        if i > 0 && (s.len() - i) % 3 == 0 {
            out.push(',');
        }
        out.push(c);
    }
    out
}
