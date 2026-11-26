//! 收集盒页的两个读命令：inbox（分组、建议去处、收集盒里的白板）和 last_organize（最近一轮整理摆了哪些、逐张撤回）。

use std::sync::Arc;

mod common;

use kb_command::{Ctx, Engine};
use kb_domain::Actor;
use kb_store::Vault;
use serde_json::{json, Value};

fn engine(name: &str) -> Arc<Engine> {
    Arc::new(Engine::new(Arc::new(Vault::open(&common::temp(name)).unwrap()), kb_command::Settings::load(None).unwrap()))
}

fn id(v: &Value) -> String {
    v["id"].as_str().unwrap().to_string()
}

#[test]
fn inbox_groups_dest_and_draft_boards() {
    let engine = engine("inbox");
    let me = Ctx::new(Actor::User);
    let a = id(&engine.exec("create", json!({ "title": "甲", "body": "第一行\n![](../files/x.png)" }), &me).unwrap());
    let region = engine.exec("keep", json!({ "turns": [{ "ask": "问", "answer": "答" }], "to": "board", "name": "读书" }), &me).unwrap()["region"].as_str().unwrap().to_string();
    engine.exec("set_property", json!({ "node": a, "key": "dest", "value": "读书" }), &me).unwrap();

    let out = engine.exec("inbox", json!({}), &me).unwrap();
    assert_eq!(out["waiting"], 1, "白板上的那张不在收集盒");
    let item = &out["items"][0];
    assert_eq!((item["text"].as_str(), item["file"].as_str()), (Some("第一行"), Some("x.png")));
    assert_eq!(item["dest"]["region"].as_str(), Some(region.as_str()));
    assert_eq!(out["groups"][0]["items"][0].as_str(), Some(a.as_str()));
    // 全是草稿的白板在收集盒；里面的卡转正后离开。
    assert_eq!(out["boards"][0]["region"].as_str(), Some(region.as_str()));
    let card = out["boards"][0]["first"].as_str().unwrap().to_string();
    engine.exec("patch", json!({ "node": card, "status": "confirmed" }), &me).unwrap();
    assert_eq!(engine.exec("inbox", json!({ "group": "topics" }), &me).unwrap()["boards"], json!([]));
}

#[test]
fn last_organize_lists_places_and_undoes_one() {
    let engine = engine("last-organize");
    let me = Ctx::new(Actor::User);
    let session = id(&engine.exec("chat_session", json!({ "title": kb_domain::ORGANIZE_SESSION }), &me).unwrap());
    let ai = Ctx { session: Some(session), ..Ctx::new(Actor::Ai) };
    let cards: Vec<String> = ["一", "二"].iter().map(|t| id(&engine.exec("create", json!({ "title": t }), &me).unwrap())).collect();
    for (i, c) in cards.iter().enumerate() {
        engine.exec("place", json!({ "node": c, "pos": [i as f64 * 400.0, 0.0] }), &ai).unwrap();
    }
    let out = engine.exec("last_organize", json!({}), &me).unwrap();
    assert!(out["at"].is_i64());
    let placed = out["placed"].as_array().unwrap();
    assert_eq!(placed.len(), 2);

    // 撤最后一张（第一张的 place 顺带建了 main 区域，先撤它会把第二张的区域也拿走）。
    engine.exec("undo", json!({ "op": placed[1]["op"] }), &me).unwrap();
    let out = engine.exec("last_organize", json!({}), &me).unwrap();
    assert_eq!(out["placed"].as_array().unwrap().len(), 1, "撤回的不再列");
    assert_eq!(engine.exec("inbox", json!({}), &me).unwrap()["waiting"], 1, "撤回的卡回到收集盒");
}
