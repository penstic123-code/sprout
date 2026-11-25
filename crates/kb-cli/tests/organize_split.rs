//! 整理时提议拆分过大的框（roadmap P10 ⑨、design/organize.md）：草稿主题的成员超过 `[pivot] split_at` 才提拆分，
//! 提议里旧主题收窄、新块各自成题（每条带 `split_of`）；只比一框（`frame`）大一点的不提。

use std::sync::Arc;

mod common;

use kb_ai::{organize, providers::FakeOrganize, Settings, SESSION_TITLE};
use kb_command::{Ctx, Engine};
use kb_domain::{Actor, Block};
use serde_json::{json, Value};

/// 建一个草稿主题，收下 `halves` 里每一簇卡（簇内两两确认相连、簇间不连），整理一次，返回待确认的 propose_topic 输入。
fn organize_topic(halves: &[usize]) -> (Arc<Engine>, std::path::PathBuf, Vec<Value>) {
    let dir = common::temp("organize-split");
    let engine = Arc::new(Engine::new(Arc::new(Vault::open(&dir).unwrap()), kb_command::Settings::load(None).unwrap()));
    let user = Ctx::new(Actor::User);
    let mut all = Vec::new();
    for (h, n) in halves.iter().enumerate() {
        let ids: Vec<String> = (0..*n).map(|i| engine.exec("create", json!({ "title": format!("卡{h}-{i}"), "body": "x", "status": "confirmed" }), &user).unwrap()["id"].as_str().unwrap().to_string()).collect();
        for (i, a) in ids.iter().enumerate() {
            for b in &ids[i + 1..] {
                engine.exec("connect", json!({ "from": a, "to": b, "type": "related" }), &user).unwrap();
            }
        }
        all.extend(ids);
    }
    engine.exec("propose_topic", json!({ "title": "大主题", "summary": "太大", "members": all }), &user).unwrap();
    let settings = Settings::load(Some(&dir)).unwrap();
    organize(engine.clone(), Arc::new(FakeOrganize), &settings, &std::sync::atomic::AtomicBool::new(false)).unwrap();
    let s = engine.store().sessions().unwrap().into_iter().find(|s| s.title == SESSION_TITLE).unwrap();
    let last = engine.store().messages(s.id).unwrap().pop().unwrap();
    let held = last.blocks.iter().filter_map(|b| if let Block::Proposal { tool, input, .. } = b { (tool == "propose_topic").then(|| serde_json::from_str(input).unwrap()) } else { None }).collect();
    (engine, dir, held)
}

use kb_store::Vault;

#[test]
fn oversized_topic_is_split_only_past_split_at() {
    // 17 + 17 = 34 张，超过 split_at（30）：旧主题收窄、一个新主题，都带 split_of。
    let (engine, dir, held) = organize_topic(&[17, 17]);
    assert_eq!(held.len(), 2, "{held:?}");
    assert!(held.iter().all(|h| h["members"].as_array().unwrap().len() <= 20));
    assert_eq!(held.iter().filter(|h| h["topic"].is_string()).count(), 1);
    drop(engine);
    common::remove(dir);

    // 13 + 12 = 25 张：比一框大、但没到 split_at，不提。
    let (engine, dir, held) = organize_topic(&[13, 12]);
    assert!(held.is_empty(), "{held:?}");
    drop(engine);
    common::remove(dir);
}
