//! 属性（design/properties.md）：set_property 写进文件、重开读回、别的改动不丢属性、撤销还原；"今天"查询。
//! 放在 kb-cli 里是因为只有这里同时接着命令层和存储。

use std::sync::Arc;

use kb_command::{Ctx, Engine};
use kb_domain::Actor;
use kb_store::Vault;
use serde_json::{json, Value};

mod common;
use common::{remove, temp};

fn open(dir: &std::path::Path) -> Engine {
    Engine::new(Arc::new(Vault::open(dir).unwrap()), kb_command::Settings::load(None).unwrap())
}

#[test]
fn property_round_trip_and_undo() {
    let dir = temp("props");
    let e = open(&dir);
    let ctx = Ctx::new(Actor::Ai);
    let run = |e: &Engine, name: &str, args: Value| e.exec(name, args, &ctx).unwrap();
    run(&e, "create", json!({ "title": "交房租" }));
    run(&e, "create", json!({ "title": "读书" }));
    let due = run(&e, "set_property", json!({ "node": "交房租", "key": "due", "value": "2026-11-20" }));
    let tags = run(&e, "set_property", json!({ "node": "交房租", "key": "tags", "items": ["生活", "钱"] }));
    run(&e, "set_property", json!({ "node": "读书", "key": "due", "value": "2026-12-01" }));
    // 别的命令改这张卡（改名）不能丢属性。
    let renamed = run(&e, "patch", json!({ "node": "交房租", "title": "交房租了" }));
    assert!(e.exec("set_property", json!({ "node": "读书", "key": "title", "value": "x" }), &ctx).is_err());

    let today = |e: &Engine| run(e, "query", json!({ "view": "today", "today": "2026-11-25" }));
    assert_eq!(today(&e)["cards"].as_array().unwrap().len(), 1);
    let done = run(&e, "set_property", json!({ "node": "交房租了", "key": "done", "value": "true" }));
    assert_eq!(today(&e)["total"], 0);

    // 重开：属性从 Markdown 读回，类型照样认。
    drop(e);
    let e = open(&dir);
    let card = run(&e, "read", json!({ "node": "交房租了" }));
    assert_eq!(card["props"], json!({ "due": "2026-11-20", "tags": ["生活", "钱"], "done": true }));
    let board = run(&e, "query", json!({ "group": "tags", "sort": [{ "key": "due", "desc": true }] }));
    assert_eq!(board["cards"][0]["title"], "读书");
    assert_eq!(board["groups"][0]["value"], "生活");

    // 撤销：勾掉的回到没做完；再倒着撤（后来的改动挡着前面的撤销）到一个属性都没有。
    run(&e, "undo", json!({ "op": done["op"] }));
    assert_eq!(today(&e)["total"], 1);
    for op in [&renamed, &tags, &due] {
        run(&e, "undo", json!({ "op": op["op"] }));
    }
    assert_eq!(today(&e)["total"], 0);
    assert_eq!(run(&e, "read", json!({ "node": "交房租" }))["props"], json!({}));
    drop(e);
    remove(dir);
}
