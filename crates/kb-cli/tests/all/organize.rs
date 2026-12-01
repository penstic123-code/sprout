//! 每日整理：假模型跑一轮，草稿转正、建议关系写进库、整轮倒着撤销回到原样、摘要写进固定的"整理"会话。

use std::sync::Arc;

use crate::common;

use kb_ai::{providers::FakeOrganize, organize, Settings, Status, SESSION_TITLE};
use kb_command::{Ctx, Engine};
use kb_domain::{Actor, Block, RelationKind, RelationStatus, Status as NodeStatus};
use kb_store::Vault;
use serde_json::json;

#[test]
fn organize_confirms_suggests_and_undoes_as_one() {
    let dir = common::temp("organize");
    let vault = Arc::new(Vault::open(&dir).unwrap());
    let engine = Arc::new(Engine::new(vault.clone(), kb_command::Settings::load(None).unwrap()));
    let user = Ctx::new(Actor::User);
    for t in ["甲", "乙"] {
        engine.exec("create", json!({ "title": t, "body": "草稿" }), &user).unwrap();
    }
    let before = engine.store().snapshot();
    let settings = Settings::load(Some(&dir)).unwrap();

    let r = organize(engine.clone(), Arc::new(FakeOrganize), Arc::new(FakeOrganize), &settings, &dir, &std::sync::atomic::AtomicBool::new(false)).unwrap();
    assert_eq!(r.status, Status::Finished);
    assert_eq!((r.confirmed, r.suggested), (2, 1));
    // 第一步（草稿转正）用量记成 routine，不再是 "organize"；第二步记成 hard 见 organize_split.rs。
    let tasks: Vec<String> = vault.usage(1).unwrap().into_iter().map(|u| u.task).collect();
    assert_eq!(tasks, ["routine"]);

    let snap = engine.store().snapshot();
    assert!(snap.nodes.values().all(|n| n.status == NodeStatus::Confirmed));
    assert!(snap.relations.iter().any(|x| x.kind == RelationKind::Semantic("related".into()) && x.status == RelationStatus::Suggested));

    // 摘要在"整理"会话里，最后一条消息是结果小卡：整轮操作 id、新增和关联的数、动过的卡。
    let s = engine.store().sessions().unwrap().into_iter().find(|s| s.title == SESSION_TITLE).unwrap();
    let mut messages = engine.store().messages(s.id).unwrap();
    let last = messages.pop().unwrap();
    assert!(matches!(&last.blocks[..], [Block::Organized { ops, added: 2, linked: 1, cards }] if *ops == r.ops && cards.len() == 2));
    let said = messages.pop().unwrap();
    assert!(matches!(&said.blocks[0], Block::Text { text } if *text == r.summary && !text.is_empty()));

    // 整轮一次撤销：倒着撤全部操作，回到整理前。
    for op in r.ops.iter().rev() {
        engine.exec("undo", json!({ "ops": [op] }), &user).unwrap();
    }
    let after = engine.store().snapshot();
    assert_eq!(after.nodes, before.nodes);
    assert_eq!(after.relations, before.relations);
    drop((engine, vault));
    common::remove(dir);
}

/// 什么都不做的模型：草稿留着不动，数一共被请求了几次。
struct Idle(std::sync::atomic::AtomicUsize);

impl kb_ai::ModelProvider for Idle {
    fn name(&self) -> &str {
        "idle"
    }
    fn stream(&self, _: &kb_ai::TurnRequest, _: &std::sync::atomic::AtomicBool, emit: &mut dyn FnMut(kb_ai::ModelEvent)) -> Result<kb_ai::Stop, kb_ai::ModelError> {
        self.0.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        emit(kb_ai::ModelEvent::Text("好".into()));
        Ok(kb_ai::Stop::EndTurn)
    }
}

/// 没处理的草稿留作草稿：整理完整跑过一次之后，没人改它们，第二次一张也不再送给模型（花费随改动走，不随积压走）。
#[test]
fn leftover_drafts_are_not_sent_again() {
    let dir = common::temp("organize-backlog");
    let vault = Arc::new(Vault::open(&dir).unwrap());
    let engine = Arc::new(Engine::new(vault.clone(), kb_command::Settings::load(None).unwrap()));
    let user = Ctx::new(Actor::User);
    for t in ["甲", "乙"] {
        engine.exec("create", json!({ "title": t, "body": "草稿" }), &user).unwrap();
    }
    let settings = Settings::load(Some(&dir)).unwrap();
    let no_cancel = std::sync::atomic::AtomicBool::new(false);
    let idle = Arc::new(Idle(Default::default()));
    organize(engine.clone(), idle.clone(), idle.clone(), &settings, &dir, &no_cancel).unwrap();
    assert!(idle.0.load(std::sync::atomic::Ordering::Relaxed) > 0, "第一次要请求模型");

    let again = Arc::new(Idle(Default::default()));
    let r = organize(engine.clone(), again.clone(), again.clone(), &settings, &dir, &no_cancel).unwrap();
    assert_eq!(again.0.load(std::sync::atomic::Ordering::Relaxed), 0, "积压的草稿不再送");
    assert!(r.ops.is_empty());
    assert!(engine.store().snapshot().nodes.values().all(|n| n.status == NodeStatus::Draft));
    drop((engine, vault));
    common::remove(dir);
}
