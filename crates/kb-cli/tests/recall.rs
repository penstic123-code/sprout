//! 闪卡复习（roadmap P12）：记一次复习能读回来，连着的进度一起撤销。

use std::sync::Arc;

use kb_command::{Ctx, Engine};
use kb_domain::{progress::Progress, Actor, Id};
use kb_store::Vault;
use serde_json::{json, Value};

mod common;
use common::{remove, temp};

#[test]
fn review_round_trip_and_undo() {
    let dir = temp("recall");
    let e = Engine::new(Arc::new(Vault::open(&dir).unwrap()), kb_command::Settings::load(None).unwrap());
    let ctx = Ctx::new(Actor::User);
    let run = |name: &str, args: Value| e.exec(name, args, &ctx);
    run("create", json!({ "title": "甲", "body": "甲的正文" })).unwrap();
    run("create", json!({ "title": "乙", "body": "乙的正文" })).unwrap();
    run("place", json!({ "node": "甲", "region": "板", "pos": [0.0, 0.0] })).unwrap();
    let made = run("update_progress", json!({ "title": "甲", "track": "learning", "region": "板", "state": "introduced", "evidence_kind": "message", "evidence": "讲过" })).unwrap();
    let comp: Id = made["component"].as_str().unwrap().parse().unwrap();
    let progress = |e: &Engine| serde_json::from_str::<Progress>(&e.store().snapshot().components[&comp].data).unwrap();
    assert_eq!(run("review_queue", json!({})).unwrap()["new_total"], 2);

    let first = run("review", json!({ "node": "甲", "grade": "good", "progress": comp })).unwrap();
    let second = run("review", json!({ "node": "甲", "grade": "good" })).unwrap();
    // 读回来：最新一条是第二次，稳定度在第一次的基础上算。
    let last = e.store().last_reviews().unwrap();
    assert_eq!(last.len(), 1);
    assert_eq!(json!(last[0].due), second["due"]);
    assert_eq!(progress(&e).evidence.len(), 2);
    assert_eq!(run("review_queue", json!({})).unwrap()["new_total"], 1);

    // 后来又复习过，前一次不能单独撤销。
    assert!(run("undo", json!({ "op": first["op"] })).is_err());
    run("undo", json!({ "op": second["op"] })).unwrap();
    assert_eq!(json!(e.store().last_reviews().unwrap()[0].due), first["due"]);
    run("undo", json!({ "op": first["op"] })).unwrap();
    assert!(e.store().last_reviews().unwrap().is_empty());
    assert_eq!(progress(&e).evidence.len(), 1);
    drop(e);
    remove(dir);
}
