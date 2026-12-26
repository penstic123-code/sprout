//! 关系白板组件：命令更新可撤销。

use std::sync::Arc;

use crate::common;
use common::{remove, temp};

use kb_command::{Ctx, Engine};
use kb_domain::{relation_board::RelationBoard, Actor, Id};
use kb_store::Vault;
use serde_json::{json, Value};

fn board(e: &Engine, id: Id) -> Option<RelationBoard> {
    e.store().snapshot().components.get(&id).map(|c| serde_json::from_str(&c.data).unwrap())
}

#[test]
fn relation_board_update_undoes() {
    let dir = temp("rb");
    let e = Engine::new(Arc::new(Vault::open(&dir).unwrap()), kb_command::Settings::load(None).unwrap());
    let ctx = Ctx::new(Actor::Ai);
    let run = |name: &str, args: Value| e.exec(name, args, &ctx);
    let card = run("create", json!({ "title": "甲" })).unwrap();
    run("place", json!({ "node": "甲", "region": "板", "new": true, "pos": [0.0, 0.0] })).unwrap();
    let card: Id = card["id"].as_str().unwrap().parse().unwrap();
    let made = run("update_relation_board", json!({ "title": "甲和乙", "region": "板", "add_nodes": [{ "card": card }, { "label": "乙" }], "add_links": [{ "from": "甲", "to": "乙", "kind": "supports" }] })).unwrap();
    let id: Id = made["component"].as_str().unwrap().parse().unwrap();
    let rb = board(&e, id).unwrap();
    assert_eq!((rb.nodes.len(), rb.links.len(), rb.nodes[0].card), (2, 1, Some(card)));
    assert_eq!(rb.nodes[0].label, "甲", "引用卡片时标签默认取标题");

    // 同标签不重复加；删节点连关系一起删；换布局。
    let up = run("update_relation_board", json!({ "component": id, "layout": "radial", "add_nodes": [{ "label": "乙" }, { "label": "丙" }], "remove_nodes": ["甲"] })).unwrap();
    let rb = board(&e, id).unwrap();
    assert_eq!((rb.nodes.len(), rb.links.len(), rb.layout.as_str()), (2, 0, "radial"));
    assert!(run("update_relation_board", json!({ "component": id, "add_links": [{ "from": "乙", "to": "没有", "kind": "x" }] })).is_err());

    e.exec("undo", json!({ "ops": [up["op"]] }), &Ctx::new(Actor::User)).unwrap();
    let rb = board(&e, id).unwrap();
    assert_eq!((rb.nodes.len(), rb.links.len(), rb.layout.as_str()), (2, 1, "force"));
    e.exec("undo", json!({ "ops": [made["op"]] }), &Ctx::new(Actor::User)).unwrap();
    assert!(board(&e, id).is_none());
    drop(e);
    remove(dir);
}

