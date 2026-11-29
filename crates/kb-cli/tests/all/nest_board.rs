//! 收集盒里的整块白板拖到另一块白板上（design/inbox.md 第 4 节）：摆的是它本身——卡不多出实例、子白板和排版都在、原区域没了；一次撤销全回去。

use std::{path::Path, sync::Arc};

use kb_command::{Ctx, Engine};
use kb_domain::Actor;
use kb_store::Vault;
use serde_json::json;

use crate::common::{remove, temp};

fn engine(dir: &Path) -> Engine {
    Engine::new(Arc::new(Vault::open(dir).unwrap()), kb_command::Settings::load(None).unwrap())
}

#[test]
fn nest_board_moves_the_board_itself() {
    let dir = temp("nest_board");
    let e = engine(&dir);
    let ctx = Ctx::new(Actor::Cli);
    let out = e.exec("keep", json!({ "turns": [{ "ask": "甲" }, { "ask": "乙" }], "to": "board", "name": "材料" }), &ctx).unwrap();
    let board = out["region"].as_str().unwrap().to_string();
    let before = e.store().snapshot();
    let kids = before.instances.iter().filter(|i| i.region.to_string() == board).count();
    let op = e.exec("nest_board", json!({ "board": board, "pos": [100.0, 100.0] }), &ctx).unwrap()["op"].as_str().unwrap().to_string();
    let s = e.store().snapshot();
    assert!(!s.regions.keys().any(|r| r.to_string() == board), "原区域没了");
    assert_eq!(s.instances.len(), before.instances.len() + 1, "只多了框，卡没有第二个实例");
    let frame = s.instances.iter().find(|i| s.nodes[&i.node].title == "材料").unwrap();
    assert_eq!(s.instances.iter().filter(|i| i.parent == Some(frame.id)).count(), kids);
    for i in before.instances.iter() {
        assert_eq!(s.instance(i.id).unwrap().pos, i.pos, "排版不变");
    }
    e.exec("undo", json!({ "op": op }), &ctx).unwrap();
    let back = e.store().snapshot();
    assert_eq!((back.instances.clone(), back.regions.clone()), (before.instances.clone(), before.regions.clone()));
    drop(e);
    remove(dir);
}

/// 从展开的收集盒白板里拖出单张卡（design/inbox.md 第 4 节）：挪的是它原来那个实例，不多出一个；带着的子实例跟着换白板；一次撤销全回去。
#[test]
fn card_dragged_out_of_inbox_board_moves_its_instance() {
    let dir = temp("inbox_board_card");
    let e = engine(&dir);
    let ctx = Ctx::new(Actor::Cli);
    e.exec("batch", json!({ "commands": [{ "name": "create", "args": { "title": "主板上的卡" } }, { "name": "place", "args": { "node": "$0", "region": "main", "pos": [0.0, 0.0] } }] }), &ctx).unwrap();
    let board = e.exec("keep", json!({ "turns": [{ "ask": "甲" }, { "ask": "乙" }], "to": "board", "name": "材料" }), &ctx).unwrap()["region"].as_str().unwrap().to_string();
    let s = e.store().snapshot();
    let (a, b) = {
        let mut on = s.instances.iter().filter(|i| i.region.to_string() == board);
        (on.next().unwrap().id, on.next().unwrap().id)
    };
    // 乙放进甲里：甲成了框，挪甲时乙要跟着换白板。
    e.exec("move", json!({ "instance": b, "pos": [0.0, 0.0], "parent": a }), &ctx).unwrap();
    let before = e.store().snapshot();
    let op = e.exec("move", json!({ "instance": a, "pos": [500.0, 500.0], "region": "main" }), &ctx).unwrap()["op"].as_str().unwrap().to_string();
    let s = e.store().snapshot();
    let main = s.region_named("main").unwrap().id;
    assert_eq!(s.instances.len(), before.instances.len(), "实例数量不变");
    assert_eq!((s.instance(a).unwrap().region, s.instance(a).unwrap().parent), (main, None), "到了主白板的根空间");
    assert_eq!(s.instance(b).unwrap().region, main, "子实例跟着换白板");
    assert!(!s.instances.iter().any(|i| i.region.to_string() == board), "原来那块白板上没有它了");
    e.exec("undo", json!({ "op": op }), &ctx).unwrap();
    assert_eq!(e.store().snapshot().instances, before.instances, "撤销后完全还原");
    drop(e);
    remove(dir);
}
