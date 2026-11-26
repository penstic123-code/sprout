//! 视图的数据层（design/views.md 包 VW1）：update_view 建 / 改 / 撤销、组件的 size 随 move 存进库并读回、
//! connect remove 删关系可撤销、收集盒查询（没摆的卡）、带时刻的到期日仍算"今天"。

use std::sync::Arc;

use kb_command::{canvas_summary, Ctx, Engine};
use kb_domain::{view::View, Actor, Id};
use kb_store::Vault;
use serde_json::{json, Value};

mod common;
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
    run(&e, "place", json!({ "node": "甲", "region": "板", "pos": [0.0, 0.0] }));
    let made = run(&e, "update_view", json!({ "title": "本周", "show": "calendar", "span": "week", "region": "板", "query": { "view": "today" }, "fields": { "due": "deadline" } }));
    let id: Id = made["component"].as_str().unwrap().parse().unwrap();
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
        e.exec("undo", json!({ "op": op["op"] }), &Ctx::new(Actor::User)).unwrap();
    }
    let c = e.store().snapshot().components[&id].clone();
    assert_eq!((c.pos, c.size), ([0.0, 0.0], None));
    assert_eq!(serde_json::from_str::<View>(&c.data).unwrap().show.key(), "calendar");
    drop(e);
    remove(dir);
}

#[test]
fn connect_remove_and_undo() {
    let dir = temp("connect_remove");
    let e = open(&dir);
    let ctx = Ctx::new(Actor::Ai);
    let run = |name: &str, args: Value| e.exec(name, args, &ctx);
    for t in ["父", "子"] {
        run("create", json!({ "title": t })).unwrap();
    }
    run("connect", json!({ "from": "父", "to": "子", "type": "child" })).unwrap();
    let kids = |e: &Engine| e.exec("query", json!({ "within": "父" }), &ctx).unwrap()["total"].as_u64().unwrap();
    assert_eq!(kids(&e), 1);
    let gone = run("connect", json!({ "from": "父", "to": "子", "type": "child", "remove": true })).unwrap();
    assert_eq!(kids(&e), 0);
    assert!(run("connect", json!({ "from": "父", "to": "子", "type": "child", "remove": true })).is_err());
    e.exec("undo", json!({ "op": gone["op"] }), &Ctx::new(Actor::User)).unwrap();
    assert_eq!(kids(&e), 1);
    drop(e);
    remove(dir);
}

#[test]
fn inbox_is_unplaced_cards_and_timed_due_is_today() {
    let dir = temp("inbox");
    let e = open(&dir);
    let ctx = Ctx::new(Actor::Ai);
    let run = |name: &str, args: Value| e.exec(name, args, &ctx).unwrap();
    for t in ["摆了", "没摆"] {
        run("create", json!({ "title": t }));
    }
    run("place", json!({ "node": "摆了", "region": "板", "pos": [0.0, 0.0] }));
    run("set_property", json!({ "node": "没摆", "key": "due", "value": "2026-11-25 09:30" }));
    let inbox = run("query", json!({ "view": "inbox" }));
    let titles: Vec<&str> = inbox["cards"].as_array().unwrap().iter().map(|c| c["title"].as_str().unwrap()).collect();
    assert_eq!(titles, ["没摆"]);
    assert_eq!(inbox["cards"][0]["props"]["due"], "2026-11-25T09:30");
    assert_eq!(run("query", json!({ "view": "today", "today": "2026-11-25" }))["total"], 1);
    drop(e);
    remove(dir);
}

#[test]
fn reparent_is_one_undo() {
    let dir = temp("reparent");
    let e = open(&dir);
    let ctx = Ctx::new(Actor::Ai);
    let run = |name: &str, args: Value| e.exec(name, args, &ctx);
    for (t, h) in [("长甲", "long"), ("长乙", "long"), ("中", "mid"), ("主题", "")] {
        run("create", json!({ "title": t })).unwrap();
        if !h.is_empty() {
            run("set_property", json!({ "node": t, "key": "horizon", "value": h })).unwrap();
        }
    }
    run("connect", json!({ "from": "长甲", "to": "中", "type": "child" })).unwrap();
    // 主题也收着它：不是目标层级，换父时不断。
    run("connect", json!({ "from": "主题", "to": "中", "type": "child" })).unwrap();
    let within = |p: &str| e.exec("query", json!({ "within": p }), &ctx).unwrap()["total"].as_u64().unwrap();
    assert!(run("reparent", json!({ "node": "长甲", "to": "中" })).is_err());
    let op = run("reparent", json!({ "node": "中", "to": "长乙" })).unwrap();
    assert_eq!([within("长甲"), within("长乙"), within("主题")], [0, 1, 1]);
    // 所属目标跟着换：中期那行的色签是新的长期。
    let goals = View { title: "目标".into(), source: Default::default(), query: serde_json::from_value(json!({ "view": "goals" })).unwrap(), show: kb_domain::view::Show::Tree, span: None, fields: Default::default(), columns: vec![], limit: None };
    let rows = kb_command::view_rows(&e.store().snapshot(), &goals, e.settings(), "2026-11-26", &[]).unwrap();
    let mid = rows.iter().find(|r| r.title == "中").unwrap();
    assert_eq!(mid.goal.as_ref().map(|g| g.title.as_str()), Some("长乙"));
    e.exec("undo", json!({ "op": op["op"] }), &Ctx::new(Actor::User)).unwrap();
    assert_eq!([within("长甲"), within("长乙"), within("主题")], [1, 0, 1]);
    drop(e);
    remove(dir);
}
