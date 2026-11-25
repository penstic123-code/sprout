//! 每日整理：假模型跑一轮，草稿转正、建议关系写进库、整轮倒着撤销回到原样、摘要写进固定的"整理"会话。

use std::sync::Arc;

mod common;

use kb_ai::{providers::FakeOrganize, organize, Settings, Status, SESSION_TITLE};
use kb_command::{Ctx, Engine};
use kb_domain::{Actor, Block, RelationKind, RelationStatus, Status as NodeStatus};
use kb_store::Vault;
use serde_json::json;

#[test]
fn organize_confirms_suggests_and_undoes_as_one() {
    let dir = common::temp("organize");
    let engine = Arc::new(Engine::new(Arc::new(Vault::open(&dir).unwrap()), kb_command::Settings::load(None).unwrap()));
    let user = Ctx::new(Actor::User);
    for t in ["甲", "乙"] {
        engine.exec("create", json!({ "title": t, "body": "草稿" }), &user).unwrap();
    }
    let before = engine.store().snapshot();
    let settings = Settings::load(Some(&dir)).unwrap();

    let r = organize(engine.clone(), Arc::new(FakeOrganize), &settings, &std::sync::atomic::AtomicBool::new(false)).unwrap();
    assert_eq!(r.status, Status::Finished);
    assert_eq!((r.confirmed, r.suggested), (2, 1));

    let snap = engine.store().snapshot();
    assert!(snap.nodes.values().all(|n| n.status == NodeStatus::Confirmed));
    assert!(snap.relations.iter().any(|x| x.kind == RelationKind::Semantic("related".into()) && x.status == RelationStatus::Suggested));

    // 摘要是"整理"会话的最后一条消息。
    let s = engine.store().sessions().unwrap().into_iter().find(|s| s.title == SESSION_TITLE).unwrap();
    let last = engine.store().messages(s.id).unwrap().pop().unwrap();
    assert!(matches!(&last.blocks[0], Block::Text { text } if *text == r.summary && !text.is_empty()));

    // 整轮一次撤销：倒着撤全部操作，回到整理前。
    for op in r.ops.iter().rev() {
        engine.exec("undo", json!({ "op": op }), &user).unwrap();
    }
    let after = engine.store().snapshot();
    assert_eq!(after.nodes, before.nodes);
    assert_eq!(after.relations, before.relations);
    drop(engine);
    common::remove(dir);
}
