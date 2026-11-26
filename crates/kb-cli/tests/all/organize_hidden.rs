//! 隐藏联系 HC2（design/organize.md）：整理给新卡写概念，找出"概念近、正文远"的一对，判断后写成 `parallels` 建议，理由进证据；
//! 同一批数据整理第二次不再提；用户拒绝过的不回来。假模型 + 假向量模型（按字哈希），不联网、不下载。

use std::{
    fs,
    sync::{atomic::AtomicBool, Arc},
    time::{Duration, Instant},
};

use crate::common;

use kb_ai::{organize, providers::FakeOrganize, Settings};
use kb_command::{Ctx, Engine};
use kb_domain::{Actor, Id, Relation, RelationKind, RelationStatus, Store, VectorStore};
use kb_store::Vault;
use serde_json::json;

fn parallels(engine: &Engine) -> Vec<Relation> {
    engine.store().snapshot().relations.iter().filter(|r| r.kind == RelationKind::Semantic("parallels".into())).cloned().collect()
}

#[test]
fn hidden_pair_is_proposed_once_and_rejection_sticks() {
    let dir = common::temp("organize-hidden");
    let vault = Arc::new(Vault::open(&dir).unwrap());
    // 假向量模型的相似度是字面共用字，门槛按它放低；正文两张卡没有共用字。
    fs::write(dir.join("settings.toml"), "[retrieval]\nembedder = \"fake\"\n[organize.hidden]\nconcept_min = 0.5\n").unwrap();
    kb_retrieval::attach(vault.clone(), &dir);
    let engine = Arc::new(Engine::new(vault.clone(), kb_command::Settings::load(None).unwrap()));
    let user = Ctx::new(Actor::User);
    let mk = |title: &str, body: &str| engine.exec("create", json!({ "title": title, "body": body }), &user).unwrap()["id"].as_str().unwrap().parse::<Id>().unwrap();
    let (a, b) = (mk("复利", "利息再生利息。"), mk("习惯养成", "每天一点点。"));
    // 后台线程算完两张卡的块（各两块）时，向量模型一定已经就绪。
    let until = Instant::now() + Duration::from_secs(20);
    while vault.all_vectors("fake").unwrap().len() < 4 {
        assert!(Instant::now() < until, "向量没算好");
        std::thread::sleep(Duration::from_millis(50));
    }
    let settings = Settings::load(Some(&dir)).unwrap();
    let run = || organize(engine.clone(), Arc::new(FakeOrganize), Arc::new(FakeOrganize), &settings, &dir, &AtomicBool::new(false)).unwrap();

    // 第一次：一对，从先建的卡指向后建的卡（两张都是新卡的同一对只留一次），理由进证据，概念不外露。
    run();
    let found = parallels(&engine);
    assert_eq!(found.len(), 1);
    let (r, src) = (&found[0], found[0].source.as_ref().unwrap());
    assert_eq!((r.from, r.to, r.status), (a, b, RelationStatus::Suggested));
    assert_eq!((src.by, src.evidence.as_str()), (Actor::Ai, "都是越积越多的道理"));
    assert!(!engine.store().snapshot().nodes[&a].body.contains("道理"));

    // 第二次：没有新卡、没改的卡，不重复提，什么也没写。
    assert!(run().ops.is_empty());
    assert_eq!(parallels(&engine).len(), 1);

    // 用户拒绝后卡改了，概念重写、从它再找一遍，这一对也不回来。
    engine.exec("reject_relation", json!({ "from": a.to_string(), "to": b.to_string(), "type": "parallels" }), &user).unwrap();
    engine.exec("patch", json!({ "node": a.to_string(), "body": "利息再生利息，越滚越大。" }), &user).unwrap();
    run();
    let found = parallels(&engine);
    assert_eq!(found.len(), 1);
    assert_eq!(found[0].status, RelationStatus::Rejected);
}

/// 隐藏联系关着，要点照写（要点给 search / list 用），概念不写、不找卡对。
#[test]
fn gist_is_written_with_hidden_connections_off() {
    let dir = common::temp("organize-gist-only");
    let vault = Arc::new(Vault::open(&dir).unwrap());
    std::fs::write(dir.join("settings.toml"), "[organize.hidden]\nenabled = false\n").unwrap();
    let engine = Arc::new(Engine::new(vault.clone(), kb_command::Settings::load(None).unwrap()));
    let user = Ctx::new(Actor::User);
    let a = engine.exec("create", json!({ "title": "复利", "body": "利息再生利息。" }), &user).unwrap()["id"].as_str().unwrap().parse::<kb_domain::Id>().unwrap();
    let settings = Settings::load(Some(&dir)).unwrap();
    organize(engine.clone(), Arc::new(FakeOrganize), Arc::new(FakeOrganize), &settings, &dir, &AtomicBool::new(false)).unwrap();
    assert!(vault.concept_hashes().unwrap().is_empty());
    assert_eq!(vault.gist(a, engine.store().snapshot().nodes[&a].text_hash()).unwrap().as_deref(), Some("要点：复利"));
    drop((engine, vault));
    common::remove(dir);
}
