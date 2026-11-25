//! 关系白板组件（roadmap P6 包 ②）：命令更新可撤销；假模型建一块关系白板、加两个节点一条关系，
//! 聊天里留下组件引用（kind = relation_board）。放在 kb-cli 里是因为只有这里同时接着 kb-ai、命令层和存储。

use std::sync::{atomic::AtomicBool, Arc};

mod common;
use common::{remove, temp};

use kb_ai::{providers::{call, text, Fake}, Chat, Settings, SessionEvent, Status};
use kb_command::{Ctx, Engine};
use kb_domain::{relation_board::RelationBoard, Actor, Block, Id};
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
    run("place", json!({ "node": "甲", "region": "板", "pos": [0.0, 0.0] })).unwrap();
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

    e.exec("undo", json!({ "op": up["op"] }), &Ctx::new(Actor::User)).unwrap();
    let rb = board(&e, id).unwrap();
    assert_eq!((rb.nodes.len(), rb.links.len(), rb.layout.as_str()), (2, 1, "force"));
    e.exec("undo", json!({ "op": made["op"] }), &Ctx::new(Actor::User)).unwrap();
    assert!(board(&e, id).is_none());
    drop(e);
    remove(dir);
}

#[test]
fn ai_builds_relation_board() {
    let dir = temp("rb-chat");
    let engine = Arc::new(Engine::new(Arc::new(Vault::open(&dir).unwrap()), kb_command::Settings::load(None).unwrap()));
    let script = vec![
        vec![
            text("画一块关系白板。"),
            call("t1", "create", json!({ "title": "甲" })),
            call("t2", "place", json!({ "node": "甲", "region": "板", "pos": [0.0, 0.0] })),
            call("t3", "update_relation_board", json!({ "title": "联系", "region": "板", "add_nodes": [{ "label": "原因" }, { "label": "结果" }], "add_links": [{ "from": "原因", "to": "结果", "kind": "causes" }] })),
        ],
        vec![text("好了。")],
    ];
    let settings = Settings::load(Some(&dir)).unwrap();
    let chat = Chat::new(engine.clone(), Arc::new(Fake::new(script)), Arc::new(Fake::new(vec![])), &settings).unwrap();
    let session = chat.new_session("测试").unwrap();
    let mut events = Vec::new();
    let status = chat.run(session, None, "讲讲原因和结果", &AtomicBool::new(false), &mut |ev| events.push(ev));
    assert_eq!(status, Status::Finished);

    let snap = engine.store().snapshot();
    let comp = snap.components.values().find(|c| c.kind == "relation_board").unwrap();
    let rb: RelationBoard = serde_json::from_str(&comp.data).unwrap();
    assert_eq!((rb.nodes.len(), rb.links.len()), (2, 1));
    // 事件和存下来的消息里都有那块关系白板的引用。
    assert!(events.iter().any(|e| matches!(e, SessionEvent::Component { component_id, kind, .. } if *component_id == comp.id && kind == "relation_board")));
    let msgs = engine.store().messages(session).unwrap();
    assert!(msgs.iter().flat_map(|m| &m.blocks).any(|b| matches!(b, Block::ComponentRef { component_id, kind, .. } if *component_id == comp.id && kind == "relation_board")));
    drop((chat, engine));
    remove(dir);
}

/// 旧库里存的是 progress_ref：照样读得出来，当作进度组件。
#[test]
fn old_progress_ref_still_reads() {
    let b: Block = serde_json::from_value(json!({ "type": "progress_ref", "component_id": Id(7), "rev": 3 })).unwrap();
    assert!(matches!(b, Block::ComponentRef { rev: 3, ref kind, .. } if kind == "progress"));
}
