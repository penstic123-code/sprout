//! note_stats：记了多少（只读，个人页的记录卡，design/ui-redesign.md「个人页规矩」）。
//! 全部卡片 = 没被合并、没被取代的笔记；按天 = 创建那天（本机日期，ULID 里的时间，同 query 的 created）；
//! 连续 = 到今天为止天天都有新卡的天数（今天还没记就从昨天数起，免得早上一打开连续就清零）；各区域 = 区域里放着的不同笔记数，多的在前。

use std::collections::{HashMap, HashSet};

use chrono::{Days, NaiveDate};
use serde::Deserialize;
use serde_json::{json, Value};

use crate::{clock::today, command::*, query::created};

pub struct NoteStats;

#[derive(Deserialize)]
struct Args {
    days: Option<u32>,
}

impl Command for NoteStats {
    fn name(&self) -> &'static str {
        "note_stats"
    }

    fn schema(&self) -> Value {
        obj(
            "记了多少：全部卡片数、本月新建、连续记录天数、最近几天每天新建几张（从旧到今天）、各区域的张数。",
            &[("days", integer("按天给最近多少天（含今天），默认 [stats] days"))],
            &[],
        )
    }

    fn plan(&self, cx: &Cx, args: Value) -> Result<Plan, String> {
        let a: Args = parse_args(args)?;
        let days = a.days.unwrap_or(cx.settings.stats.days).max(1);
        let snap = cx.snap;
        let live: HashSet<_> = snap.nodes.values().filter(|n| !n.status.retired()).map(|n| n.id).collect();
        let mut per_day: HashMap<String, u64> = HashMap::new();
        for id in &live {
            if let Some(d) = created(*id) {
                *per_day.entry(d).or_default() += 1;
            }
        }
        let now = today();
        let end = NaiveDate::parse_from_str(&now, "%Y-%m-%d").map_err(|e| e.to_string())?;
        let count = |d: NaiveDate| per_day.get(&d.format("%Y-%m-%d").to_string()).copied().unwrap_or(0);
        let back = |k: u32| end.checked_sub_days(Days::new(k as u64));
        let series: Vec<u64> = (0..days).rev().map(|k| back(k).map_or(0, count)).collect();
        let first = if count(end) > 0 { 0 } else { 1 };
        let streak = (first..).take_while(|&k| back(k).is_some_and(|d| count(d) > 0)).count();
        let month: u64 = per_day.iter().filter(|(d, _)| d.starts_with(&now[..7])).map(|(_, n)| n).sum();
        let mut regions: HashMap<_, HashSet<_>> = HashMap::new();
        for i in snap.instances.iter().filter(|i| live.contains(&i.node)) {
            regions.entry(i.region).or_default().insert(i.node);
        }
        let mut regions: Vec<_> = regions.into_iter().filter_map(|(r, ns)| Some((snap.regions.get(&r)?, ns.len()))).collect();
        regions.sort_by(|a, b| b.1.cmp(&a.1).then(a.0.id.cmp(&b.0.id)));
        Ok(Plan::read(json!({
            "today": now,
            "total": live.len(),
            "month": month,
            "streak": streak,
            "days": series,
            "regions": regions.iter().map(|(r, n)| json!({ "id": r.id, "name": r.name, "count": n })).collect::<Vec<_>>(),
        })))
    }
}
