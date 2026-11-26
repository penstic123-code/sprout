//! 个人页的数（design/ui-redesign.md「个人页规矩」）：把 `note_stats`、`usage_days` 两个命令的回答读成页面要的样子。
//! 只在这里认命令回答的字段；规矩（格子几档、柱怎么分两种）也在这里，画法在 me_page.rs，摆放在 me_layout.rs。
//! 读不到的字段当 0 / 空：命令失败时页面照样画出空的卡，不报错（失败已在命令线程打日志）。

use serde_json::Value;

/// 一个区域：色是数据到达时按 `Theme::region_solid` 算好的（每帧不再解析样式），名字和张数照命令。
pub struct RegionCount {
    pub color: Option<kb_theme::Rgba>,
    pub name: String,
    pub count: u64,
}

/// AI 一种活本月的合计。
#[derive(Default)]
pub struct TaskSum {
    pub requests: u64,
    pub tokens: u64,
    pub cost: f64,
}

#[derive(Default)]
pub struct MeData {
    /// 今天（本机日期 YYYY-MM-DD，命令给的）。
    pub today: String,
    pub total: u64,
    pub month: u64,
    pub streak: u64,
    /// 最近每天新建几张，从旧到今天。
    pub days: Vec<u64>,
    pub regions: Vec<RegionCount>,
    /// 本月每天的花费 [对话, 整理]（美元），一月几天就几项；今天以后是 None。
    pub spend: Vec<Option<[f64; 2]>>,
    /// 本月 [对话, 整理] 的合计。
    pub tasks: [TaskSum; 2],
}

/// 用量表里的活归到两种柱：每日整理是 routine，其余（chat、hard）都是对话。
fn kind(task: &str) -> usize {
    usize::from(task == "routine")
}

impl MeData {
    pub fn read(notes: &Value, usage: &Value, theme: &kb_theme::Theme, snap: &kb_domain::Snapshot) -> MeData {
        let n = |v: &Value| v.as_u64().unwrap_or(0);
        let today = notes["today"].as_str().unwrap_or_default().to_string();
        let regions = notes["regions"]
            .as_array()
            .into_iter()
            .flatten()
            .map(|r| RegionCount { color: r["id"].as_str().and_then(|s| s.parse().ok()).and_then(|id| theme.region_solid(snap.regions.get(&id)?.style.as_deref())), name: r["name"].as_str().unwrap_or_default().to_string(), count: n(&r["count"]) })
            .collect();
        let (spend, tasks) = month_usage(&today, usage);
        MeData {
            total: n(&notes["total"]),
            month: n(&notes["month"]),
            streak: n(&notes["streak"]),
            days: notes["days"].as_array().into_iter().flatten().map(n).collect(),
            regions,
            spend,
            tasks,
            today,
        }
    }

    /// 本月是几月（顶上 "11 月"）。
    pub fn month_no(&self) -> u32 {
        self.today.get(5..7).and_then(|m| m.parse().ok()).unwrap_or(0)
    }

    /// 本月总花费。
    pub fn month_cost(&self) -> f64 {
        self.tasks.iter().map(|t| t.cost).sum()
    }
}

/// 一天 n 张算第几档深浅：levels 是第 1–4 档的门槛（[ui.me] levels），0 张是第 0 档。
pub fn level(n: u64, levels: &[f32; 4]) -> usize {
    levels.iter().filter(|&&t| n as f32 >= t).count()
}

/// 本月每天的花费和两种活的合计。一月几天按今天所在的月算（chrono 只在这里用来数天数和星期）。
fn month_usage(today: &str, usage: &Value) -> (Vec<Option<[f64; 2]>>, [TaskSum; 2]) {
    let Ok(date) = chrono::NaiveDate::parse_from_str(today, "%Y-%m-%d") else { return (Vec::new(), Default::default()) };
    use chrono::Datelike;
    let first = date.with_day(1).expect("1 号");
    let next = first.checked_add_months(chrono::Months::new(1)).expect("下个月");
    let len = (next - first).num_days() as usize;
    let mut spend: Vec<Option<[f64; 2]>> = (0..len).map(|i| (i < date.day() as usize).then_some([0.0; 2])).collect();
    let mut tasks: [TaskSum; 2] = Default::default();
    for u in usage["days"].as_array().into_iter().flatten() {
        let Some(day) = u["day"].as_str().and_then(|d| chrono::NaiveDate::parse_from_str(d, "%Y-%m-%d").ok()) else { continue };
        if day.year() != date.year() || day.month() != date.month() {
            continue;
        }
        let k = kind(u["task"].as_str().unwrap_or_default());
        let cost = u["cost"].as_f64().unwrap_or(0.0);
        if let Some(Some(s)) = spend.get_mut(day.day0() as usize) {
            s[k] += cost;
        }
        let t = &mut tasks[k];
        t.requests += u["requests"].as_u64().unwrap_or(0);
        t.tokens += ["input", "cache_write", "cache_read", "output"].iter().map(|f| u[*f].as_u64().unwrap_or(0)).sum::<u64>();
        t.cost += cost;
    }
    (spend, tasks)
}

/// 今天是星期几（周一 = 0）：格子一列一周、周一在上，最后一列只排到今天。
pub fn weekday(today: &str) -> usize {
    use chrono::Datelike;
    chrono::NaiveDate::parse_from_str(today, "%Y-%m-%d").map_or(6, |d| d.weekday().num_days_from_monday() as usize)
}

/// 往前 k 天是几月几号（格子顶上的月份标在每月 1 号所在的那一列）。
pub fn day_back(today: &str, k: usize) -> Option<(u32, u32)> {
    use chrono::Datelike;
    let d = chrono::NaiveDate::parse_from_str(today, "%Y-%m-%d").ok()?.checked_sub_days(chrono::Days::new(k as u64))?;
    Some((d.month(), d.day()))
}

/// token 数写短：1.9M、820K。
pub fn short(n: u64) -> String {
    match n {
        n if n >= 1_000_000 => format!("{:.1}M", n as f64 / 1e6),
        n if n >= 1_000 => format!("{}K", n / 1_000),
        n => n.to_string(),
    }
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
