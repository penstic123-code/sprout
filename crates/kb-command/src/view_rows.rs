//! 视图出行（design/views.md）：视图的查询跑一遍，每张卡出一行。纯函数，只读快照；后台出数（kb-app views.rs）和概要都读它。
//! 行里先放规范字段（用户把 due 叫成 deadline，行里仍是 due），再放列，所以画法不用管用户起的名字。

use kb_domain::prop::{key_ok, value, Op, Query};
use kb_domain::view::{Feed, Row, Show, View};
use kb_domain::Snapshot;

use crate::{goals::Goals, query, Settings};

/// `today` 同 `query::run`：调用方给，规则里不读时钟。
pub fn rows(snap: &Snapshot, view: &View, settings: &Settings, today: &str) -> Result<Vec<Row>, String> {
    let q = query::resolve(settings, view.query.view.as_deref(), view.query.query.clone())?;
    rows_of(snap, view, settings, &q, today)
}

/// 后台出数的一整份：行、表格的列、字段名对照、拖进来要写的属性。
pub fn feed(snap: &Snapshot, view: &View, settings: &Settings, today: &str) -> Result<Feed, String> {
    let q = query::resolve(settings, view.query.view.as_deref(), view.query.query.clone())?;
    let rows = rows_of(snap, view, settings, &q, today)?;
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
    let fields = settings.view.fields.iter().map(|(name, default)| (name.clone(), view.fields.get(name).unwrap_or(default).clone())).collect();
    Ok(Feed { rows, columns, fields, drop: drop_values(&q, today), group: q.group.clone(), focus: None })
}

/// 拖进视图 = 让这张卡符合查询：只有 `eq` 条件说得出"该写成什么"（`ne`、`le` 这类有无数个值），卡本身的键（kind、title……）不能写。
fn drop_values(q: &Query, today: &str) -> Vec<(String, String)> {
    q.filter
        .iter()
        .filter(|c| c.op == Op::Eq && key_ok(&c.key))
        .filter_map(|c| Some((c.key.clone(), c.value.as_deref().map(|v| if v == "today" { today } else { v })?.to_string())))
        .collect()
}

fn rows_of(snap: &Snapshot, view: &View, settings: &Settings, q: &Query, today: &str) -> Result<Vec<Row>, String> {
    let found = query::run(snap, q, today)?;
    // 分组用的键一定要在行里，看板才分得出列。
    let extra = q.group.iter().chain(&view.columns);
    let named = |name: &str| view.fields.get(name).or_else(|| settings.view.fields.get(name)).map_or(name.to_string(), Clone::clone);
    let (horizon_key, done_key) = (named("horizon"), named("done"));
    let tree = query::Containment::of(snap);
    let goals = Goals { snap, tree: &tree, horizon_key: &horizon_key, colors: &settings.view.goal_colors };
    // 目标树沿包含关系展开（展开到的卡不过筛选），别的画法就是查询结果本身。
    let list = if view.show == Show::Tree { query::expand(&tree, &found.cards) } else { found.cards.iter().map(|&id| (id, None)).collect() };
    Ok(list
        .into_iter()
        .filter_map(|(id, parent)| {
            let node = snap.nodes.get(&id)?;
            let mine = snap.props.get(&id).map(Vec::as_slice).unwrap_or_default();
            let mut props = Vec::new();
            // 已经按规范名放进来的属性（due 叫 deadline 时就是 deadline），列里不再出一次。
            let mut mapped = Vec::new();
            for (name, default) in &settings.view.fields {
                let key = view.fields.get(name).unwrap_or(default);
                if let Some((_, raw)) = mine.iter().find(|(k, _)| k == key) {
                    props.push((name.clone(), value(raw)));
                    mapped.push(key);
                }
            }
            let columns: Vec<&String> = if view.columns.is_empty() { mine.iter().map(|(k, _)| k).collect() } else { view.columns.iter().collect() };
            for key in columns.into_iter().chain(extra.clone()) {
                if !mapped.contains(&key) && !props.iter().any(|(k, _)| k == key) {
                    if let Some((_, raw)) = mine.iter().find(|(k, _)| k == key) {
                        props.push((key.clone(), value(raw)));
                    }
                }
            }
            let cover = (view.show == Show::Gallery).then(|| cover(&node.body)).flatten();
            Some(Row { id, title: node.title.clone(), props, cover, goal: goals.goal(id), parent, level: goals.level(id, &done_key) })
        })
        .collect())
}

/// 正文里第一张库内图片（同卡片的图片槽认法：单独成段的图片，录音、视频不算）。
fn cover(body: &str) -> Option<std::sync::Arc<str>> {
    use kb_domain::{markdown::{self, Kind}, media::{self, Media}};
    markdown::parse(body).into_iter().find_map(|b| match b.kind {
        Kind::Image { dest } => media::path(&dest).filter(|p| !matches!(Media::of(p), Some(Media::Audio | Media::Video))).map(Into::into),
        _ => None,
    })
}
