//! AI 后端集成测试：假模型跑一轮“建两张卡、放到白板、连一条线、embed”。
//! 检查卡片和关系写进库、操作的 actor 是 ai 且带会话 id、embed 在消息里留下白板引用、AI 的每一步都能撤销。
//! 放在 kb-cli 里是因为只有这里同时接着 kb-ai、命令层和存储。

use std::sync::{atomic::AtomicBool, Arc};

mod common;

use kb_ai::{providers::{call, text, Fake}, Chat, Settings, Status};
use kb_command::{Ctx, Engine};
use kb_domain::{Actor, Block, Change, RelationKind, Status as NodeStatus};
use kb_store::Vault;
use serde_json::json;

#[test]
fn ai_turn_builds_cards_and_every_step_undoes() {
    let dir = common::temp("chat");
    let engine = Arc::new(Engine::new(Arc::new(Vault::open(&dir).unwrap()), kb_command::Settings::load(None).unwrap()));
    let script = vec![
        vec![
            text("建两张卡。"),
            call("t1", "create", json!({ "title": "甲", "body": "第一张" })),
            call("t2", "create", json!({ "title": "乙", "body": "第二张" })),
            call("t3", "place", json!({ "node": "甲", "region": "板", "pos": [0.0, 0.0] })),
            call("t4", "place", json!({ "node": "乙", "region": "板", "pos": [200.0, 0.0] })),
            call("t5", "connect", json!({ "from": "乙", "to": "甲", "type": "supports" })),
            call("t6", "embed", json!({ "canvas_id": "板" })),
        ],
        vec![text("好了。")],
    ];
    let settings = Settings::load(Some(&dir)).unwrap();
    let chat = Chat::new(engine.clone(), Arc::new(Fake::new(script)), &settings).unwrap();
    let session = chat.new_session("测试").unwrap();
    let status = chat.run(session, None, "帮我建两张卡", &AtomicBool::new(false), &mut |_| {});
    assert_eq!(status, Status::Finished);

    // 卡片、关系、实例都写进了库；AI 新建的卡是草稿。
    let snap = engine.store().snapshot();
    assert_eq!(snap.nodes.len(), 2);
    assert!(snap.nodes.values().all(|n| n.status == NodeStatus::Draft));
    assert!(snap.relations.iter().any(|r| r.kind == RelationKind::Semantic("supports".into())));
    assert_eq!(snap.instances.len(), 2);

    // 改了卡片、实例、区域的操作全部 actor = ai 并带会话 id；会话和用户那句话是 user。
    let ops = engine.store().ops_after(0).unwrap();
    let edits: Vec<_> = ops.iter().filter(|o| o.op.changes.iter().any(|c| !matches!(c, Change::Session { .. } | Change::Message { .. }))).collect();
    assert_eq!(edits.len(), 5);
    assert!(edits.iter().all(|o| o.op.actor == Actor::Ai && o.op.session.as_deref() == Some(&session.to_string())));
    assert!(ops.iter().filter(|o| o.op.actor == Actor::User).count() >= 2);

    // embed 在助手消息里留下白板引用；工具结果回给了模型。
    let msgs = engine.store().messages(session).unwrap();
    let canvas = msgs.iter().flat_map(|m| &m.blocks).find_map(|b| if let Block::CanvasRef { canvas_id, .. } = b { Some(*canvas_id) } else { None }).unwrap();
    assert_eq!(snap.regions[&canvas].name, "板");
    assert!(msgs.iter().flat_map(|m| &m.blocks).filter(|b| matches!(b, Block::ToolResult { is_error: false, .. })).count() == 6);

    // 每一步都能撤销：倒着一个个撤，回到空白。
    let ctx = Ctx::new(Actor::User);
    for o in edits.iter().rev() {
        engine.exec("undo", json!({ "op": o.op.id }), &ctx).unwrap();
    }
    let snap = engine.store().snapshot();
    assert!(snap.nodes.is_empty() && snap.instances.is_empty() && snap.regions.is_empty());
    drop((chat, engine));
    common::remove(dir);
}
