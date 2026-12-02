//! 日期窗口（design/views.md VW5）：日历、时间线看的是哪几天。`offset` 是界面上翻了几页（上一页 -1、下一页 +1、今天 0；界面状态，不存），
//! 一页的长短由视图的 `span` 定：日 1 天、周 7 天、月（整周铺满，前后补邻月的日子）。出数（view_rows.rs）按这几天筛 `due`，大库不必把每张有日期的卡都送去画。

use chrono::{Datelike, Days, Months, NaiveDate};
use kb_domain::view::{Clock, Day, Show, Span, View};

const NAMES: [&str; 7] = ["周一", "周二", "周三", "周四", "周五", "周六", "周日"];

/// 视图的页长：日历默认周，时间线默认月；别的画法没有日期窗口。
fn span(view: &View) -> Option<Span> {
    match view.show {
        Show::Calendar => Some(view.span.unwrap_or(Span::Week)),
        Show::Timeline => Some(view.span.unwrap_or(Span::Month)),
        _ => None,
    }
}

fn day(d: NaiveDate) -> Day {
    Day { date: d.format("%Y-%m-%d").to_string(), name: NAMES[d.weekday().num_days_from_monday() as usize] }
}

/// 窗口里从 `first` 起连续 `n` 天。
fn run(first: NaiveDate, n: u64) -> Vec<Day> {
    (0..n).map(|i| day(first + Days::new(i))).collect()
}

/// 包含 d 的那一周的第一天（按 week_start：0 = 周一）。
fn week_first(d: NaiveDate, week_start: u32) -> NaiveDate {
    d - Days::new(u64::from((d.weekday().num_days_from_monday() + 7 - week_start) % 7))
}

/// `today` 不是 YYYY-MM-DD 就没有窗口（None）。
pub fn clock(view: &View, today: &str, offset: i32, week_start: u32) -> Option<Clock> {
    let span = span(view)?;
    let t = NaiveDate::parse_from_str(today, "%Y-%m-%d").ok()?;
    let (n, by) = (u64::from(offset.unsigned_abs()), offset < 0);
    let shift = |step: u64| if by { t - Days::new(n * step) } else { t + Days::new(n * step) };
    let (anchor, days) = match span {
        Span::Day => (shift(1), run(shift(1), 1)),
        Span::Week => (shift(7), run(week_first(shift(7), week_start), 7)),
        Span::Month => {
            let m = if by { t - Months::new(offset.unsigned_abs()) } else { t + Months::new(offset.unsigned_abs()) };
            let first = m.with_day(1).expect("每月都有 1 号");
            let last = first + Months::new(1) - Days::new(1);
            let start = week_first(first, week_start);
            let weeks = (week_first(last, week_start) - start).num_days() as u64 / 7 + 1;
            (m, run(start, weeks * 7))
        }
    };
    Some(Clock { days, anchor: anchor.format("%Y-%m-%d").to_string(), now: format!("{today}T00:00") })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn view(show: Show, span: Option<Span>) -> View {
        View { title: String::new(), source: Default::default(), query: Default::default(), show, span, fields: Default::default(), columns: Vec::new(), limit: None, plain: false }
    }

    #[test]
    fn windows_follow_span_and_offset() {
        let at = |show, span, off| clock(&view(show, span), "2026-11-26", off, 0).unwrap();
        // 周：周一起七天，翻一页就是下一周。
        let w = at(Show::Calendar, None, 0);
        assert_eq!((w.days[0].date.as_str(), w.days[6].date.as_str()), ("2026-11-23", "2026-11-29"));
        assert_eq!(at(Show::Calendar, None, -1).days[0].date, "2026-11-16");
        // 日：就一天。
        assert_eq!(at(Show::Calendar, Some(Span::Day), 2).days.len(), 1);
        // 月：11 月 1 日是周日、30 日是周一，整周铺满是 6 周（10-26 … 12-06）。
        let m = at(Show::Calendar, Some(Span::Month), 0);
        assert_eq!((m.days.len(), m.days[0].date.as_str(), m.days[41].date.as_str()), (42, "2026-10-26", "2026-12-06"));
        // 翻到下个月（12 月）。
        assert_eq!(at(Show::Timeline, None, 1).anchor, "2026-12-26");
        // 没有日期窗口的画法。
        assert!(clock(&view(Show::List, None), "2026-11-26", 0, 0).is_none());
    }
}
