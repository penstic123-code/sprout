//! 隐藏联系 HC1（design/organize.md）：整理开头给新卡写概念，表里一张卡一组；
//! 卡没改不重写，正文改了哈希变了就重写；概念不进快照和 Markdown。假模型，不联网。

use std::{
    collections::HashSet,
    sync::{atomic::AtomicBool, Arc},
};

mod common;

use kb_ai::{organize, providers::FakeOrganize, Settings};
use kb_command::{Ctx, Engine};
use kb_domain::{Actor, Store, VectorStore};
use kb_store::Vault;
use serde_json::json;

#[test]
fn concepts_follow_card_hash() {
    let dir = common::temp("organize-concepts");
    let vault = Arc::new(Vault::open(&dir).unwrap());
    let engine = Arc::new(Engine::new(vault.clone(), kb_command::Settings::load(None).unwrap()));
    let user = Ctx::new(Actor::User);
    let mk = |title: &str, body: &str| engine.exec("create", json!({ "title": title, "body": body }), &user).unwrap()["id"].as_str().unwrap().parse::<kb_domain::Id>().unwrap();
    let (a, b) = (mk("复利", "利息再生利息。"), mk("习惯养成", "每天一点点。"));
    let settings = Settings::load(Some(&dir)).unwrap();
    let run = || organize(engine.clone(), Arc::new(FakeOrganize), Arc::new(FakeOrganize), &settings, &dir, &AtomicBool::new(false)).unwrap();
    let texts = |id| vault.concepts("m").unwrap().into_iter().filter(|c| c.node == id).map(|c| c.text).collect::<Vec<_>>();

    run();
    let first = vault.concept_hashes().unwrap();
    assert_eq!(first.keys().copied().collect::<HashSet<_>>(), HashSet::from([a, b]));
    assert_eq!(texts(a), ["道理一：复利", "道理二：复利"]);
    // 要点和概念同一个请求写完；读要点按当前哈希，卡一改就拿不出来，整理重写后才有新的。
    let gist = |id| vault.gist(id, engine.store().snapshot().nodes[&id].text_hash()).unwrap();
    assert_eq!(gist(a).as_deref(), Some("要点：复利"));

    // 没改：一行不动。正文改了：只有这张卡的哈希变、概念重写。
    run();
    assert_eq!(vault.concept_hashes().unwrap(), first);
    engine.exec("patch", json!({ "node": a.to_string(), "body": "利息再生利息，越滚越大。" }), &user).unwrap();
    assert_eq!(gist(a), None);
    run();
    assert_eq!(gist(a).as_deref(), Some("要点：复利"));
    let second = vault.concept_hashes().unwrap();
    assert_ne!(second[&a], first[&a]);
    assert_eq!(second[&b], first[&b]);

    // 概念不进快照里的卡（对人隐形）。
    assert!(!engine.store().snapshot().nodes[&a].body.contains("道理"));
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
