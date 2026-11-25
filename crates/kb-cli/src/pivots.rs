//! `kb <知识库> pivots [--json]`：算一遍多层枢纽（kb-ai 的 pivot_map，和整理用的同一份），
//! `--json` 按交换格式打印（design/space.md 交换格式，实验室网页读它）；不带就每层一行数目。耗时打到 stderr。

use std::{
    collections::{HashMap, HashSet},
    path::Path,
    sync::Arc,
    time::Instant,
};

use kb_ai::{affinity, pivot_map, Settings};
use kb_command::Engine;
use kb_domain::{Id, RelationKind, RelationStatus};
use kb_graph::Member;
use serde_json::{json, Value};

pub fn run(vault: &Path, engine: Arc<Engine>, args: &[String]) -> Result<(), String> {
    let as_json = match args {
        [] => false,
        [flag] if flag == "--json" => true,
        _ => return Err("用法：kb <知识库文件夹> pivots [--json]".into()),
    };
    let s = Settings::load(Some(vault))?.pivot;
    let snap = engine.store().snapshot();
    let t = Instant::now();
    let map = pivot_map(&snap, &s);
    eprintln!("{} 张卡、{} 条亲近边、{} 个枢纽，用时 {:.2} 秒", map.cards.len(), map.edges.len(), map.pivots.len(), t.elapsed().as_secs_f64());
    if !as_json {
        let top = map.pivots.iter().filter(|p| p.parent.is_none()).count();
        let housed = map.pivots.iter().flat_map(|p| &p.members).filter(|m| matches!(m, Member::Card(_))).count();
        for level in 0..map.pivots.iter().map(|p| p.level + 1).max().unwrap_or(0) {
            let here: Vec<_> = map.pivots.iter().filter(|p| p.level == level).collect();
            let hubs = here.iter().filter(|p| p.centre.is_some()).count();
            println!("第 {level} 层：{} 个枢纽（{hubs} 个是中心卡）", here.len());
        }
        println!("最上层：{top} 个枢纽 + {} 张散卡", map.cards.len() - housed);
        return Ok(());
    }
    // 枢纽的 id：认回的旧 id，新长出的用 p<下标>。
    let pid = |k: usize| map.pivots[k].old.map_or(format!("p{k}"), |o| o.to_string());
    let mut home: HashMap<Id, usize> = HashMap::new();
    for (k, p) in map.pivots.iter().enumerate() {
        for m in &p.members {
            if let Member::Card(c) = m {
                home.insert(*c, k);
            }
        }
    }
    let hub_of: HashSet<Id> = map.pivots.iter().filter_map(|p| p.centre).collect();
    let cards: Vec<Value> = map.cards.iter().map(|c| json!({ "id": c, "title": snap.nodes[c].title, "pivot": home.get(c).map(|k| pid(*k)), "hub": hub_of.contains(c) })).collect();
    let pivots: Vec<Value> = map
        .pivots
        .iter()
        .enumerate()
        .map(|(k, p)| {
            // 名字：旧主题的名字、中心卡的标题；新的主题枢纽留空，等整理时 AI 起名。
            let name = p.old.or(p.centre).and_then(|id| snap.nodes.get(&id)).map_or(String::new(), |n| n.title.clone());
            json!({ "id": pid(k), "name": name, "parent": p.parent.map(pid), "centre": p.centre, "level": p.level })
        })
        .collect();
    let edges: Vec<Value> = snap
        .relations
        .iter()
        .filter(|r| map.cards.binary_search(&r.from).is_ok() && map.cards.binary_search(&r.to).is_ok())
        .filter_map(|r| {
            let w = affinity(r, &s)?;
            let kind = match &r.kind {
                RelationKind::Semantic(k) => k.clone(),
                RelationKind::Reference => "reference".into(),
                RelationKind::Contains => "contains".into(),
                RelationKind::SpatialParent => return None,
            };
            let status = if r.status == RelationStatus::Confirmed { "confirmed" } else { "suggested" };
            Some(json!({ "a": r.from, "b": r.to, "status": status, "kind": kind, "weight": (w * 100.0).round() / 100.0 }))
        })
        .collect();
    println!("{}", json!({ "cards": cards, "pivots": pivots, "edges": edges }));
    Ok(())
}
