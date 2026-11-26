//! 整理时提议拆分过大的框（roadmap P10 ⑨、design/organize.md）：草稿主题的成员超过 `[pivot] split_at` 才拆，
//! 提议里旧主题收窄、新块各自成题（每条带 `split_of`）；只比一框（`frame`）大一点的不提；只接受新块也不会让卡同属两个主题。

use std::{path::PathBuf, sync::Arc};

mod common;

use kb_ai::{organize, providers::FakeOrganize, Settings, SESSION_TITLE};
use kb_command::{Ctx, Engine};
use kb_domain::{Actor, Block, Id, RelationKind};
use kb_store::Vault;
use serde_json::{json, Value};

struct Run {
    engine: Arc<Engine>,
    dir: PathBuf,
    topic: Id,
    message: String,
    /// 待确认的 propose_topic：(块下标, 输入)。
    held: Vec<(usize, Value)>,
}

/// tag：临时库的名字（测试并行跑，不能同名）。建一个草稿主题，收下 `clusters` 里每一簇卡（簇内两两确认相连、簇间不连），整理一次。
fn organize_topic(tag: &str, clusters: &[usize]) -> Run {
    let dir = common::temp(tag);
    let vault = Arc::new(Vault::open(&dir).unwrap());
    let engine = Arc::new(Engine::new(vault.clone(), kb_command::Settings::load(None).unwrap()));
    let user = Ctx::new(Actor::User);
    let mut all = Vec::new();
    for (h, n) in clusters.iter().enumerate() {
        let ids: Vec<String> = (0..*n).map(|i| engine.exec("create", json!({ "title": format!("卡{h}-{i}"), "body": "x", "status": "confirmed" }), &user).unwrap()["id"].as_str().unwrap().to_string()).collect();
        for (i, a) in ids.iter().enumerate() {
            for b in &ids[i + 1..] {
                engine.exec("connect", json!({ "from": a, "to": b, "type": "related" }), &user).unwrap();
            }
        }
        all.extend(ids);
    }
    let topic = engine.exec("propose_topic", json!({ "title": "大主题", "summary": "太大", "members": all }), &user).unwrap()["id"].as_str().unwrap().parse().unwrap();
    let settings = Settings::load(Some(&dir)).unwrap();
    organize(engine.clone(), Arc::new(FakeOrganize), Arc::new(FakeOrganize), &settings, &dir, &std::sync::atomic::AtomicBool::new(false)).unwrap();
    // 没有草稿，没有第 ① 步：routine 的用量只可能来自开头写概念那一个请求（按天、活、模型合计成一行）。
    assert!(vault.usage(1).unwrap().iter().filter(|u| u.task != "hard").count() <= 1);
    let s = engine.store().sessions().unwrap().into_iter().find(|s| s.title == SESSION_TITLE).unwrap();
    // 没有提议时整理不往会话里写，没有最后一条消息。
    let last = engine.store().messages(s.id).unwrap().pop();
    let held = last.iter().flat_map(|m| &m.blocks).enumerate().filter_map(|(i, b)| if let Block::Proposal { tool, input, .. } = b { (tool == "propose_topic").then(|| (i, serde_json::from_str(input).unwrap())) } else { None }).collect();
    Run { engine, dir, topic, message: last.map(|m| m.id.to_string()).unwrap_or_default(), held }
}

fn members(r: &Run, topic: Id) -> usize {
    r.engine.store().snapshot().relations.iter().filter(|x| x.from == topic && x.kind == RelationKind::Contains).count()
}

#[test]
fn oversized_topic_is_split_only_past_split_at() {
    // 17 + 17 = 34 张，超过 split_at（30）：旧主题收窄、一个新主题，都带 split_of。
    let r = organize_topic("organize-split", &[17, 17]);
    assert_eq!(r.held.len(), 2, "{:?}", r.held);
    assert!(r.held.iter().all(|(_, h)| h["members"].as_array().unwrap().len() <= 20));
    assert!(r.held.iter().filter(|(_, h)| h["topic"].is_null()).all(|(_, h)| h["split_of"] == json!(r.topic)));
    // 只接受新块：它的成员从原主题里拿出来，原主题收窄到 17，卡不会同属两个主题。
    let (new, _) = r.held.iter().find(|(_, h)| h["topic"].is_null()).unwrap();
    r.engine.exec("accept", json!({ "message": r.message, "index": new }), &Ctx::new(Actor::User)).unwrap();
    assert_eq!(members(&r, r.topic), 17);
    drop(r.engine);
    common::remove(r.dir);

    // 8 × 4 = 32 张：留旧 id 的那块直接是改成员，不会和新块重复；一共四条。
    let r = organize_topic("organize-split", &[8, 8, 8, 8]);
    assert_eq!(r.held.len(), 4, "{:?}", r.held);
    assert_eq!(r.held.iter().filter(|(_, h)| h["topic"].is_string()).count(), 1);
    drop(r.engine);
    common::remove(r.dir);

    // 13 + 12 = 25 张：比一框大、但没到 split_at，不提。
    let r = organize_topic("organize-split", &[13, 12]);
    assert!(r.held.is_empty(), "{:?}", r.held);
    drop(r.engine);
    common::remove(r.dir);
}

#[test]
fn declined_proposal_is_not_proposed_again_and_undo_restores_it() {
    let r = organize_topic("organize-decline", &[17, 17]);
    let user = Ctx::new(Actor::User);
    let waiting_before = kb_ai::waiting(&r.engine).len();
    assert!(waiting_before >= r.held.len());
    let mut ops = Vec::new();
    for (i, _) in &r.held {
        ops.push(r.engine.exec("decline", json!({ "message": r.message, "index": i }), &user).unwrap()["op"].as_str().unwrap().to_string());
    }
    assert!(engine_blocks(&r).iter().all(|b| matches!(b, Block::Proposal { declined: true, accepted: false, .. })));
    assert_eq!(kb_ai::waiting(&r.engine).len(), waiting_before - r.held.len());
    // 拒绝没有改任何卡；再整理，同样的提议不再出现。
    assert!(r.engine.exec("accept", json!({ "message": r.message, "index": r.held[0].0 }), &user).is_err());
    let settings = Settings::load(Some(&r.dir)).unwrap();
    let again = organize(r.engine.clone(), Arc::new(FakeOrganize), Arc::new(FakeOrganize), &settings, &r.dir, &std::sync::atomic::AtomicBool::new(false)).unwrap();
    assert_eq!(again.held, 0, "{}", again.summary);
    // 撤销拒绝：块回到待确认。
    for op in ops.iter().rev() {
        r.engine.exec("undo", json!({ "op": op }), &user).unwrap();
    }
    assert!(engine_blocks(&r).iter().all(|b| matches!(b, Block::Proposal { declined: false, accepted: false, .. })));
    // 两处（白板的框、聊天栏的按钮）读的待确认列表里，这几条又出现了。
    assert_eq!(kb_ai::waiting(&r.engine).len(), waiting_before, "撤销拒绝后待确认列表应复原");
    drop(r.engine);
    common::remove(r.dir);
}

/// 第一次整理留下的那条消息里的全部块。
fn engine_blocks(r: &Run) -> Vec<Block> {
    let s = r.engine.store().sessions().unwrap().into_iter().find(|s| s.title == SESSION_TITLE).unwrap();
    r.engine.store().messages(s.id).unwrap().into_iter().find(|m| m.id.to_string() == r.message).unwrap().blocks
}
