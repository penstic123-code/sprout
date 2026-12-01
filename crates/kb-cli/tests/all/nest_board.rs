//! 收集盒里的白板拖到地图上（design/inbox.md 第 4 节，map.md 第 9 节）：「做成白板」留下的是架子上的一个框，
//! 摆的是它本身——`move` 回落点，卡不多出实例、框里的子树和排版都在；一次撤销全回去。
//! 老库里"全是草稿的区域"那种白板才走 `nest_board`（把区域搬成框）。

use std::{path::Path, sync::Arc};

use kb_command::{Ctx, Engine};
use kb_domain::Actor;
use kb_store::Vault;
use serde_json::json;

use crate::common::{remove, temp};

fn engine(dir: &Path) -> Engine {
    Engine::new(Arc::new(Vault::open(dir).unwrap()), kb_command::Settings::load(None).unwrap())
}

/// 主白板上先有一张卡（有了主白板才有落点）。
fn with_main(e: &Engine, ctx: &Ctx) {
    e.exec("batch", json!({ "commands": [{ "name": "create", "args": { "title": "主板上的卡" } }, { "name": "place", "args": { "node": "$0", "region": "main", "pos": [0.0, 0.0] } }] }), ctx).unwrap();
}

/// 整块白板拖到主白板上：挪的是架子上那个框本身，不多实例；框里的卡跟着换区域、局部坐标不变；一次撤销全回去。
#[test]
fn nest_board_moves_the_board_itself() {
    let dir = temp("nest_board");
    let e = engine(&dir);
    let ctx = Ctx::new(Actor::Cli);
    with_main(&e, &ctx);
    let frame = e.exec("keep", json!({ "turns": [{ "ask": "甲" }, { "ask": "乙" }], "to": "board", "name": "材料" }), &ctx).unwrap()["frame"].as_str().unwrap().to_string();
    let before = e.store().snapshot();
    let kids = before.instances.iter().filter(|i| i.parent.is_some_and(|p| p.to_string() == frame)).count();
    assert_eq!(kids, 2);
    let op = e.exec("move", json!({ "instance": frame, "pos": [100.0, 100.0], "region": "main" }), &ctx).unwrap()["op"].as_str().unwrap().to_string();
    let s = e.store().snapshot();
    let main = s.region_named("main").unwrap().id;
    assert_eq!(s.instances.len(), before.instances.len(), "框就是它自己，没有多出实例");
    let f = s.instances.iter().find(|i| i.id.to_string() == frame).unwrap();
    assert_eq!((f.region, f.parent, f.pos), (main, None, [100.0, 100.0]), "到了主白板的根空间");
    let inside: Vec<_> = s.instances.iter().filter(|i| i.parent == Some(f.id)).collect();
    assert_eq!(inside.len(), kids, "子树还挂在框下");
    for i in inside {
        assert_eq!(i.region, main, "卡跟着换白板");
        assert_eq!(i.pos, before.instance(i.id).unwrap().pos, "排版不变");
    }
    e.exec("undo", json!({ "ops": [op] }), &ctx).unwrap();
    assert_eq!(e.store().snapshot().instances, before.instances, "撤销后完全还原");
    drop(e);
    remove(dir);
}

/// 从展开的收集盒白板里拖出单张卡（design/inbox.md 第 4 节）：挪的是它原来那个实例，不多出一个；带着的子实例跟着换白板；一次撤销全回去。
#[test]
fn card_dragged_out_of_inbox_board_moves_its_instance() {
    let dir = temp("inbox_board_card");
    let e = engine(&dir);
    let ctx = Ctx::new(Actor::Cli);
    with_main(&e, &ctx);
    let frame = e.exec("keep", json!({ "turns": [{ "ask": "甲" }, { "ask": "乙" }], "to": "board", "name": "材料" }), &ctx).unwrap()["frame"].as_str().unwrap().to_string();
    let s = e.store().snapshot();
    let (a, b) = {
        let mut on = s.instances.iter().filter(|i| i.parent.is_some_and(|p| p.to_string() == frame));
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
    assert!(!s.instances.iter().any(|i| i.parent.is_some_and(|p| p.to_string() == frame) && i.id == a), "原来那个框里没有它了");
    e.exec("undo", json!({ "ops": [op] }), &ctx).unwrap();
    assert_eq!(e.store().snapshot().instances, before.instances, "撤销后完全还原");
    drop(e);
    remove(dir);
}
