//! 日期的说法和算法：页面里写"几月几日、周几、今天/昨天、刚才"都问这一处，用词和写法只有一种。
//! 时钟只从 `kb_command::clock` 来（now 由调用方传进来，这里不读本机钟，演示和测试才能固定时间）。

use chrono::{DateTime, Datelike, Local, NaiveDate, TimeZone};

const WEEK: [&str; 7] = ["周一", "周二", "周三", "周四", "周五", "周六", "周日"];
/// "刚才"的窗口（秒）：只在同一天里生效。
const JUST_NOW: i64 = 300;

pub fn local(ts: i64) -> Option<DateTime<Local>> {
    Local.timestamp_opt(ts, 0).single()
}

/// "11 月 25 日"。
pub fn md(d: NaiveDate) -> String {
    format!("{} 月 {} 日", d.month(), d.day())
}

/// "周三"。
pub fn weekday(d: NaiveDate) -> &'static str {
    WEEK[d.weekday().num_days_from_monday() as usize]
}

/// now 所在那天的本机零点（Unix 秒）；读不出来就退回一天前。
pub fn local_midnight(now: i64) -> i64 {
    local(now)
        .and_then(|t| t.date_naive().and_hms_opt(0, 0, 0))
        .and_then(|n| Local.from_local_datetime(&n).earliest())
        .map_or(now - 86_400, |t| t.timestamp())
}

/// ts 比 now 早几天（按本机日历日）；读不出时间就没有。
fn days_ago(ts: i64, now: i64) -> Option<i64> {
    Some((local(now)?.date_naive() - local(ts)?.date_naive()).num_days())
}

/// 当天写"今天"，前一天写"昨天"，再早写"11 月 25 日"。
pub fn day_label(ts: i64, now: i64) -> String {
    match days_ago(ts, now) {
        Some(0) => "今天".into(),
        Some(1) => "昨天".into(),
        _ => local(ts).map_or_else(String::new, |t| md(t.date_naive())),
    }
}

/// 同一天里 5 分钟内才算"刚才"：别的天（比如固定了时钟的演示数据）不会写"刚才"。
pub fn just_now(ts: i64, now: i64) -> bool {
    days_ago(ts, now) == Some(0) && (now - ts).abs() < JUST_NOW
}

/// "YYYY-MM-DD" → ("11 月 25 日", "周三")；读不懂就原样、不写周几。
pub fn words(day: &str) -> (String, String) {
    match NaiveDate::parse_from_str(day, "%Y-%m-%d") {
        Ok(d) => (md(d), weekday(d).to_string()),
        Err(_) => (day.to_string(), String::new()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn just_now_is_same_day_only() {
        let noon = Local.with_ymd_and_hms(2026, 11, 25, 12, 0, 0).unwrap().timestamp();
        assert!(just_now(noon - 60, noon));
        assert!(!just_now(noon - 600, noon));
        assert!(!just_now(noon - 86_400, noon));
    }
}
