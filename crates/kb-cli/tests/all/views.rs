//! 视图的数据层（design/views.md 包 VW1）：update_view 建 / 改 / 撤销、组件的 size 随 move 存进库并读回、
//! connect remove 删关系可撤销、收集盒查询（没摆的卡）、带时刻的到期日仍算"今天"。

use std::sync::Arc;

use kb_command::{canvas_summary, Ctx, Engine};
use kb_domain::{view::View, Actor, Id};
use kb_store::Vault;
use serde_json::{json, Value};

use crate::common;
use common::{remove, temp};

fn open(dir: &std::path::Path) -> Engine {
    Engine::new(Arc::new(Vault::open(dir).unwrap()), kb_command::Settings::load(None).unwrap())
}

#[test]
fn view_round_trip_move_size_and_undo() {
    let dir = temp("views");
    let e = open(&dir);
    let ctx = Ctx::new(Actor::Ai);
    let run = |e: &Engine, name: &str, args: Value| e.exec(name, args, &ctx).unwrap();
    run(&e, "create", json!({ "title": "甲" }));
    run(&e, "place", json!({ "node": "甲", "region": "板", "new": true, "pos": [0.0, 0.0] }));
    let made = run(&e, "update_view", json!({ "title": "本周", "show": "calendar", "span": "week", "region": "板", "query": { "view": "today" }, "fields": { "due": "deadline" } }));
    let id: Id = made["component"].as_str().unwrap().parse().unwrap();
    // 没给位置的组件放在区域左上角；新区域摆在根空间的空处，所以先记下它落在哪。
    let start = e.store().snapshot().components[&id].pos;
    assert!(e.exec("update_view", json!({ "component": id, "fields": { "nope": "x" } }), &ctx).is_err());
    let moved = run(&e, "move", json!({ "instance": id, "pos": [10.0, 20.0], "size": [300.0, 200.0] }));
    let edit = run(&e, "update_view", json!({ "component": id, "show": "board", "query": { "group": "tags" } }));

    drop(e);
    let e = open(&dir);
    let snap = e.store().snapshot();
    let c = &snap.components[&id];
    assert_eq!((c.pos, c.size), ([10.0, 20.0], Some([300.0, 200.0])));
    let v: View = serde_json::from_str(&c.data).unwrap();
    assert_eq!((v.show.key(), v.query.query.group.as_deref(), v.query.view.as_deref()), ("board", Some("tags"), None));
    let region = snap.region_named("板").unwrap().id;
    assert!(canvas_summary(&snap, e.settings(), Some(region), 10).iter().any(|l| l.contains("「本周」board 1 张卡")));

    for op in [&edit, &moved] {
        e.exec("undo", json!({ "ops": [op["op"]] }), &Ctx::new(Actor::User)).unwrap();
    }
    let c = e.store().snapshot().components[&id].clone();
    assert_eq!((c.pos, c.size), (start, None));
    assert_eq!(serde_json::from_str::<View>(&c.data).unwrap().show.key(), "calendar");
    drop(e);
    remove(dir);
}


/// 固定系统页和模板对齐：旧库的日程页只有前 3 块，对齐后补齐 5 块；已有块被挪过的回到模板位置；再对齐什么都不改。
#[test]
fn plan_page_syncs_to_template_once() {
    let dir = temp("plansync");
    let e = open(&dir);
    let ctx = Ctx::new(Actor::User);
    let made = e.exec("update_page", json!({ "template": "plan" }), &ctx).unwrap();
    let page: Id = made["page"].as_str().unwrap().parse().unwrap();
    let blocks = |e: &Engine| {
        let mut v: Vec<_> = e.store().snapshot().components.values().filter(|c| c.region == page).cloned().collect();
        v.sort_by_key(|c| c.id);
        v
    };
    assert_eq!(blocks(&e).len(), 7);
    // 退回旧库的样子：拿掉后加的四块，再把四象限挪走。
    let old = blocks(&e);
    let gone: Vec<_> = old.iter().filter(|c| c.data.contains("\"calendar\"") || c.data.contains("\"todo\"") || c.data.contains("\"heatmap\"")).map(|c| c.id).collect();
    e.exec("update_page", json!({ "page": page, "drop": gone }), &ctx).unwrap();
    let matrix = old.iter().find(|c| c.data.contains("\"matrix\"")).unwrap();
    e.exec("move", json!({ "moves": [{ "node": matrix.id, "pos": [5.0, 5.0] }] }), &ctx).ok();
    assert_eq!(blocks(&e).len(), 3);
    let sync = |e: &Engine| e.exec("update_page", json!({ "sync": "plan" }), &ctx).unwrap();
    sync(&e);
    let after = blocks(&e);
    assert_eq!(after.len(), 7);
    assert!(after.iter().any(|c| c.id == matrix.id), "已有块的 id 不变");
    assert_eq!(after.iter().find(|c| c.id == matrix.id).unwrap().pos, matrix.pos, "位置回到模板的");
    let rev = e.store().snapshot().rev;
    assert!(sync(&e).get("op").is_none());
    assert_eq!(e.store().snapshot().rev, rev, "再对齐不写入");
    drop(e);
    remove(dir);
}
