//! 聊天选中的几轮留成卡（keep）和搜对话（search_chat）：放进收集盒只建卡、做成白板多一块区域和摆好的实例，
//! 一次操作能整个撤销；搜对话按标题和消息文字找。

use std::sync::Arc;

mod common;

use kb_command::{Ctx, Engine};
use kb_domain::{Actor, Status};
use kb_store::Vault;
use serde_json::json;

#[test]
fn keep_turns_to_inbox_and_board_undo_whole() {
    let dir = common::temp("keep");
    let engine = Arc::new(Engine::new(Arc::new(Vault::open(&dir).unwrap()), kb_command::Settings::load(None).unwrap()));
    let ctx = Ctx::new(Actor::User);
    let turns = json!([{ "ask": "什么是熵\n再详细点", "answer": "混乱度" }, { "ask": "第二问", "answer": "" }]);

    engine.exec("keep", json!({ "turns": turns, "to": "inbox" }), &ctx).unwrap();
    let snap = engine.store().snapshot();
    assert_eq!(snap.nodes.len(), 2);
    assert!(snap.instances.is_empty() && snap.regions.is_empty());
    let first = snap.nodes.values().find(|n| n.title == "什么是熵").expect("标题取第一行");
    assert_eq!((first.status, first.body.as_str()), (Status::Draft, "什么是熵\n再详细点\n\n混乱度"));

    let out = engine.exec("keep", json!({ "turns": turns, "to": "board", "name": "熵" }), &ctx).unwrap();
    let snap = engine.store().snapshot();
    assert_eq!((snap.nodes.len(), snap.instances.len()), (4, 2));
    assert_eq!(snap.regions[&out["region"].as_str().unwrap().parse().unwrap()].name, "熵");

    // 同名再做一块：白板名加序号，不并进旧的。
    let again = engine.exec("keep", json!({ "turns": turns, "to": "board", "name": "熵" }), &ctx).unwrap();
    assert!(engine.store().snapshot().region_named("熵 2").is_some());

    // 每次一个操作：撤销最近两次，回到只有收集盒那两张。
    for op in [again["op"].clone(), out["op"].clone()] {
        engine.exec("undo", json!({ "op": op }), &ctx).unwrap();
    }
    let snap = engine.store().snapshot();
    assert_eq!((snap.nodes.len(), snap.instances.len(), snap.regions.len()), (2, 0, 0));
    assert!(engine.exec("keep", json!({ "turns": [{ "ask": "  " }], "to": "inbox" }), &ctx).is_err());
    drop(engine);
    common::remove(dir);
}

#[test]
fn search_chat_finds_title_and_text() {
    let dir = common::temp("search-chat");
    let engine = Arc::new(Engine::new(Arc::new(Vault::open(&dir).unwrap()), kb_command::Settings::load(None).unwrap()));
    let ctx = Ctx::new(Actor::User);
    let s = engine.exec("chat_session", json!({ "title": "读书笔记" }), &ctx).unwrap()["id"].as_str().unwrap().to_string();
    engine.exec("chat_session", json!({ "title": "别的" }), &ctx).unwrap();
    engine.exec("chat_append", json!({ "session": s, "messages": [{ "role": "user", "blocks": [{ "type": "text", "text": "讲讲 Entropy 的定义" }] }] }), &ctx).unwrap();

    let by_text = engine.exec("search_chat", json!({ "query": "entropy 定义" }), &ctx).unwrap();
    assert_eq!(by_text["hits"].as_array().unwrap().len(), 1);
    assert_eq!(by_text["hits"][0]["session"], json!(s));
    assert!(by_text["hits"][0]["snippet"].as_str().unwrap().contains("Entropy"));
    let by_title = engine.exec("search_chat", json!({ "query": "读书" }), &ctx).unwrap();
    assert_eq!(by_title["hits"].as_array().unwrap().len(), 1);
    assert!(engine.exec("search_chat", json!({ "query": "不存在" }), &ctx).unwrap()["hits"].as_array().unwrap().is_empty());
    drop(engine);
    common::remove(dir);
}
