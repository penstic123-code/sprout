//! 数据库重建之后的白板：笔记回来了，位置没有。

use kb_command::{Ctx, Engine};
use kb_domain::{Actor, Store};
use kb_store::Vault;
use serde_json::{json, Value};

/// 白板位置回不来：笔记从 Markdown 重建好了，但没有任何实例。全放进一个区域，
/// 先摆成方格再用力导向布局（有关系的靠近）。区域和主题的划分以后由每日整理做。
pub fn board(vault: &Vault, engine: &Engine) {
    let snap = vault.snapshot();
    let mut ids: Vec<_> = snap.nodes.values().map(|n| (n.title.clone(), n.id)).collect();
    if ids.is_empty() {
        return;
    }
    ids.sort();
    let spacing = kb_theme::load(&[]).expect("内置主题").layout.spacing;
    let cols = (ids.len() as f64).sqrt().ceil() as usize;
    let nodes = ids.iter().enumerate().map(|(i, (_, id))| kb_layout::Node { id: *id, pos: [(i % cols) as f64 * spacing, (i / cols) as f64 * spacing], pinned: false }).collect();
    let edges = snap.relations.iter().filter(|r| r.live()).map(|r| kb_layout::Edge { a: r.from, b: r.to, weight: 1.0, lane: 0 }).collect();
    let force = kb_layout::get("force").expect("force 布局已注册");
    let places: Vec<Value> = force
        .run(&kb_layout::Input { nodes, edges, spacing })
        .into_iter()
        .map(|(id, pos)| json!({ "name": "place", "args": { "node": id, "region": "恢复的笔记", "pos": pos } }))
        .collect();
    // 同一批里两次 place 到一个新区域会建两个区域：先放一个建出区域，再放其余。
    for batch in [&places[..1], &places[1..]] {
        if !batch.is_empty() {
            engine.exec("batch", json!({ "commands": batch }), &Ctx::new(Actor::User)).unwrap_or_else(|e| panic!("重建白板失败：{e}"));
        }
    }
}
