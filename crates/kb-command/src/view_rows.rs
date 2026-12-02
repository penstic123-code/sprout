//! 视图出行（design/views.md）：视图的查询跑一遍，每张卡出一行。纯函数，只读快照；后台出数（kb-app views.rs）和概要都读它。
//! 行里先放规范字段（用户把 due 叫成 deadline，行里仍是 due），再放列，所以画法不用管用户起的名字。

use kb_domain::prop::{self, key_ok, value, Cond, Op, Query};
use std::collections::HashMap;

use kb_domain::progress::{self, Progress};
use kb_domain::view::{Chip, Clock, Day, Feed, Given, Heat, Row, Show, Source, View};
use kb_domain::{Id, Snapshot};

use crate::{goals::{pick, Goals}, query, view_window, Settings};

/// `today` 同 `query::run`：调用方给，规则里不读时钟。`waiting` 是还没点的整理提议（库在命令线程那边，快照里没有，调用方递来），只有 `waiting` 来源读它。
pub fn rows(snap: &Snapshot, view: &View, settings: &Settings, today: &str, given: &Given) -> Result<Vec<Row>, String> {
    rows_in(snap, view, settings, today, given, None)
}

/// 同 `rows`；`window` 是日历、时间线翻到的那几天：只留 `due` 落在这几天里的卡（日期窗口，kb-command view_window.rs）。
fn rows_in(snap: &Snapshot, view: &View, settings: &Settings, today: &str, given: &Given, window: Option<&Clock>) -> Result<Vec<Row>, String> {
    match view.source {
        Source::Cards => {
            let mut q = query::resolve(settings, view.query.view.as_deref(), view.query.query.clone())?;
            if let Some(days) = window.map(|c| &c.days).filter(|d| !d.is_empty()) {
                let due = settings.view.field(Some(view), "due");
                // 条件只写日期就按"那一天"比（query.rs keep），带时刻的卡落在最后一天也算在内。
                let at = |op, d: &Day| Cond { key: due.into(), op, value: Some(d.date.clone()) };
                q.filter.extend([at(Op::Ge, &days[0]), at(Op::Le, &days[days.len() - 1])]);
            }
            rows_of(snap, view, settings, &q, today)
        }
        Source::Progress => Ok(progress_rows(snap, view, settings)),
        Source::Waiting => Ok(limit(given.waiting.iter().map(|w| Row { id: w.message, title: w.label.clone(), index: Some(w.index), tool: Some(w.tool.clone()), ..Row::default() }).collect(), view)),
        Source::Decks => Ok(limit(given.due.to_vec(), view)),
        Source::Reading => Ok(limit(given.reading.to_vec(), view)),
    }
}

fn limit(mut rows: Vec<Row>, view: &View) -> Vec<Row> {
    rows.truncate(view.limit.unwrap_or(usize::MAX));
    rows
}

/// 所有进度组件，按标题排；颜色按组件 id 取（同目标色）。
fn progress_rows(snap: &Snapshot, view: &View, settings: &Settings) -> Vec<Row> {
    let mut rows: Vec<Row> = snap
        .components
        .values()
        .filter(|c| c.kind == progress::KIND)
        .filter_map(|c| {
            let mut row = serde_json::from_str::<Progress>(&c.data).ok()?.row(c.id);
            row.chip = Some(Chip { title: String::new(), region: None, tint: pick(&settings.view.goal_colors, c.id) });
            Some(row)
        })
        .collect();
    rows.sort_by(|a, b| a.title.cmp(&b.title).then(a.id.cmp(&b.id)));
    limit(rows, view)
}

/// 后台出数的一整份：行、表格的列、字段名对照、拖进来要写的属性。
/// `offset`：日历、时间线翻了几页（0 = 今天所在那页，界面状态）。
pub fn feed(snap: &Snapshot, view: &View, settings: &Settings, today: &str, given: &Given, offset: i32) -> Result<Feed, String> {
    let q = query::resolve(settings, view.query.view.as_deref(), view.query.query.clone())?;
    let clock = view_window::clock(view, today, offset, settings.view.week_start);
    // 热力图只数天数，不出行（一万张卡不必抄一万行标题）。
    let heat = if view.show == Show::Heatmap { Some(heat(snap, &q, settings, today)?) } else { None };
    let rows = if heat.is_some() { Vec::new() } else { rows_in(snap, view, settings, today, given, clock.as_ref())? };
    let columns = if view.columns.is_empty() {
        let mut seen: Vec<String> = Vec::new();
        for (k, _) in rows.iter().flat_map(|r| &r.props) {
            if !seen.contains(k) {
                seen.push(k.clone());
            }
        }
        seen
    } else {
        view.columns.clone()
    };
    let fields = settings.view.fields.keys().map(|name| (name.clone(), settings.view.field(Some(view), name).to_string())).collect();
    Ok(Feed { rows, heat, columns, heads: Vec::new(), fields, drop: drop_values(&q, today), fresh: fresh_values(&q, today, settings, view), group: q.group.clone(), focus: None, clock })
}

fn heat(snap: &Snapshot, q: &Query, settings: &Settings, today: &str) -> Result<Heat, String> {
    let found = query::run(snap, q, today)?;
    let per_day = query::per_day(found.cards.iter().copied());
    calendar_of(today, settings.stats.days, |day| per_day.get(day).copied().unwrap_or(0))
}

/// 到 today 为止 `days` 天的热力图数：每天几张由 `count`（YYYY-MM-DD → 张数）给。个人页也用它排格子。
pub fn calendar_of(today: &str, days: u32, count: impl Fn(&str) -> u64) -> Result<Heat, String> {
    use chrono::Datelike;
    let end = chrono::NaiveDate::parse_from_str(today, "%Y-%m-%d").map_err(|e| e.to_string())?;
    let mut out = Heat { days: Vec::new(), weekday: end.weekday().num_days_from_monday() as usize, months: Vec::new() };
    for back in (0..days as u64).rev() {
        let Some(d) = end.checked_sub_days(chrono::Days::new(back)) else { continue };
        out.days.push(count(&d.format("%Y-%m-%d").to_string()));
        if d.day() == 1 {
            out.months.push((back as usize, d.month()));
        }
    }
    Ok(out)
}

/// 拖进视图 = 让这张卡符合查询：只有 `eq` 条件说得出"该写成什么"（`ne`、`le` 这类有无数个值），卡本身的键（kind、title……）不能写。
fn drop_values(q: &Query, today: &str) -> Vec<(String, String)> {
    q.filter
        .iter()
        .filter(|c| c.op == Op::Eq && key_ok(&c.key))
        .filter_map(|c| Some((c.key.clone(), c.value.as_deref().map(|v| if v == "today" { today } else { v })?.to_string())))
        .collect()
}

/// 新写一项：`eq`、`has` 的值照写（`has` 的值写成整段文字，查询认得出来），只要求"有"的键取设置里的默认；同一个键先到先得。
/// 四象限的两根轴（紧急、重要）一起补：位置就是这两个值，只写一个另一个落在轴心上。
fn fresh_values(q: &Query, today: &str, settings: &Settings, view: &View) -> Vec<(String, String)> {
    let defaults = &settings.view.fresh;
    let axes = (view.show == Show::Matrix).then(|| ["urgency", "importance"].map(|n| settings.view.field(Some(view), n).to_string())).into_iter().flatten();
    let mut out: Vec<(String, String)> = Vec::new();
    let mut put = |k: &str, v: &str| {
        if key_ok(k) && !out.iter().any(|(o, _)| o == k) {
            out.push((k.to_string(), if v == "today" { today } else { v }.to_string()));
        }
    };
    for c in &q.filter {
        match c.op {
            Op::Eq | Op::Has => c.value.as_deref().into_iter().for_each(|v| put(&c.key, v)),
            Op::Exists => defaults.get(&c.key).into_iter().for_each(|v| put(&c.key, v)),
            _ => {}
        }
    }
    for k in axes {
        defaults.get(&k).into_iter().for_each(|v| put(&k, v));
    }
    out
}

fn rows_of(snap: &Snapshot, view: &View, settings: &Settings, q: &Query, today: &str) -> Result<Vec<Row>, String> {
    let found = query::run(snap, q, today)?;
    // 区域色签只有待办、最近的小卡和周历事件画：别的画法不查，省一遍实例扫描。
    let chips = matches!(view.show, Show::Todo | Show::Gallery | Show::Calendar).then(|| chips(snap));
    // 分组用的键一定要在行里，看板才分得出列。
    let extra = q.group.iter().chain(&view.columns);
    let (horizon_key, done_key) = (settings.view.field(Some(view), "horizon"), settings.view.field(Some(view), "done"));
    let tree = query::Containment::of(snap);
    let goals = Goals { snap, tree: &tree, horizon_key, colors: &settings.view.goal_colors };
    // 目标树沿包含关系展开（展开到的卡不过筛选），别的画法就是查询结果本身。
    let list = if view.show == Show::Tree { query::expand(&tree, &found.cards) } else { found.cards.iter().map(|&id| (id, None)).collect() };
    let rows = list
        .into_iter()
        .filter_map(|(id, parent)| {
            let node = snap.nodes.get(&id)?;
            let mine = snap.props.get(&id).map(Vec::as_slice).unwrap_or_default();
            let mut props = Vec::new();
            // 已经按规范名放进来的属性（due 叫 deadline 时就是 deadline），列里不再出一次。
            let mut mapped = Vec::new();
            for name in settings.view.fields.keys() {
                let key = settings.view.field(Some(view), name);
                if let Some(raw) = prop::get(mine, key) {
                    props.push((name.clone(), value(raw)));
                    mapped.push(key);
                }
            }
            let columns: Vec<&String> = if view.columns.is_empty() { mine.iter().map(|(k, _)| k).filter(|k| !prop::internal(k)).collect() } else { view.columns.iter().collect() };
            for key in columns.into_iter().chain(extra.clone()) {
                if !mapped.contains(&key.as_str()) && !props.iter().any(|(k, _)| k == key) {
                    if let Some(raw) = prop::get(mine, key) {
                        props.push((key.clone(), value(raw)));
                    }
                }
            }
            let cover = (view.show == Show::Gallery).then(|| cover(&node.body)).flatten();
            let chip = chips.as_ref().and_then(|c| c.get(&id).cloned());
            Some(Row { id, title: node.title.clone(), props, cover, goal: goals.goal(id), parent, level: goals.level(id, done_key), chip, index: None, tool: None })
        })
        .collect();
    Ok(limit(rows, view))
}

/// 每张卡的区域色签：卡在哪块白板上（第一处，实例按存的顺序），白板名 + 白板 id（颜色 feed 落地时按主题填）。
fn chips(snap: &Snapshot) -> HashMap<Id, Chip> {
    let mut out = HashMap::new();
    for i in &snap.instances {
        if let (false, Some(r)) = (out.contains_key(&i.node), snap.regions.get(&i.region)) {
            out.insert(i.node, Chip { title: r.name.clone(), region: Some(i.region), tint: None });
        }
    }
    out
}

/// 正文里第一张库内图片（同卡片的图片槽认法：单独成段的图片，录音、视频不算）。
fn cover(body: &str) -> Option<std::sync::Arc<str>> {
    use kb_domain::{markdown::{self, Kind}, media::{self, Media}};
    markdown::parse(body).into_iter().find_map(|b| match b.kind {
        Kind::Image { dest } => media::path(&dest).filter(|p| !matches!(Media::of(p), Some(Media::Audio | Media::Video))).map(Into::into),
        _ => None,
    })
}
