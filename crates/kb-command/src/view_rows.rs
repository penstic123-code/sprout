//! 视图出行（design/views.md）：视图的查询跑一遍，每张卡出一行。纯函数，只读快照；后台出数和概要都读它。
//! 行里先放规范字段（用户把 due 叫成 deadline，行里仍是 due），再放列，所以画法不用管用户起的名字。

use kb_domain::prop::value;
use kb_domain::view::{Row, View};
use kb_domain::Snapshot;

use crate::{query, Settings};

/// `today` 同 `query::run`：调用方给，规则里不读时钟。
pub fn rows(snap: &Snapshot, view: &View, settings: &Settings, today: &str) -> Result<Vec<Row>, String> {
    let q = query::resolve(settings, view.query.view.as_deref(), view.query.query.clone())?;
    let found = query::run(snap, &q, today)?;
    // 分组用的键一定要在行里，看板才分得出列。
    let extra = q.group.iter().chain(&view.columns);
    Ok(found
        .cards
        .iter()
        .map(|id| {
            let mine = snap.props.get(id).map(Vec::as_slice).unwrap_or_default();
            let mut props = Vec::new();
            for (name, default) in &settings.view.fields {
                let key = view.fields.get(name).unwrap_or(default);
                if let Some((_, raw)) = mine.iter().find(|(k, _)| k == key) {
                    props.push((name.clone(), value(raw)));
                }
            }
            let columns: Vec<&String> = if view.columns.is_empty() { mine.iter().map(|(k, _)| k).collect() } else { view.columns.iter().collect() };
            for key in columns.into_iter().chain(extra.clone()) {
                if !props.iter().any(|(k, _)| k == key) {
                    if let Some((_, raw)) = mine.iter().find(|(k, _)| k == key) {
                        props.push((key.clone(), value(raw)));
                    }
                }
            }
            Row { id: *id, title: snap.nodes[id].title.clone(), props }
        })
        .collect())
}
