//! 建议关系（design/organize.md 自动连接）：建议 → 确认 → 撤销；建议 → 拒绝 → 正文没变不再提 → 改正文后可以再提；
//! 每张卡建议上限的替换规则；写进 frontmatter 再读回不变；P7b 之前的 `suggested_` 前缀打开时转换一次。

use std::{fs, sync::Arc};

mod common;

use kb_command::{Ctx, Engine};
use kb_domain::{Actor, Id, RelationKind, RelationStatus, Snapshot};
use kb_store::Vault;
use serde_json::{json, Value};

fn open(dir: &std::path::Path) -> Engine {
    Engine::new(Arc::new(Vault::open(dir).unwrap()), kb_command::Settings::load(None).unwrap())
}

/// A 的语义关系里通向 to 的那条的状态。
fn status(snap: &Snapshot, from: Id, to: Id) -> Option<RelationStatus> {
    snap.relations.iter().find(|r| r.from == from && r.to == to && matches!(r.kind, RelationKind::Semantic(_))).map(|r| r.status)
}

#[test]
fn suggest_confirm_reject_cap_and_legacy() {
    let dir = common::temp("suggest");
    let engine = open(&dir);
    let (user, ai) = (Ctx::new(Actor::User), Ctx { model: Some("test-model".into()), ..Ctx::new(Actor::Ai) });
    let ids: Vec<Id> = ["A", "B", "C", "D", "E", "F", "G"]
        .iter()
        .map(|t| engine.exec("create", json!({ "title": t, "body": "正文" }), &user).unwrap()["id"].as_str().unwrap().parse().unwrap())
        .collect();
    let [a, b, c, d, e, f, g] = ids[..] else { unreachable!() };
    let suggest = |to: Id, conf: f64| engine.exec("suggest", json!({ "from": a, "to": to, "type": "related", "confidence": conf, "evidence": "同一件事" }), &ai);
    let edge = |to: Id| json!({ "from": a, "to": to, "type": "related" });
    let snap = || engine.store().snapshot();

    // 建议 → 确认 → 撤销：回到建议。
    suggest(b, 0.9).unwrap();
    assert_eq!(status(&snap(), a, b), Some(RelationStatus::Suggested));
    let op = engine.exec("confirm_relation", edge(b), &user).unwrap()["op"].as_str().unwrap().to_string();
    assert_eq!(status(&snap(), a, b), Some(RelationStatus::Confirmed));
    engine.exec("undo", json!({ "op": op }), &user).unwrap();
    assert_eq!(status(&snap(), a, b), Some(RelationStatus::Suggested));

    // 建议 → 拒绝 → 同一正文不再提 → 改正文后可以再提。
    suggest(c, 0.5).unwrap();
    engine.exec("reject_relation", edge(c), &user).unwrap();
    assert_eq!(status(&snap(), a, c), Some(RelationStatus::Rejected));
    assert!(suggest(c, 0.99).is_err());
    engine.exec("patch", json!({ "node": a, "body": "正文改过了" }), &user).unwrap();
    suggest(c, 0.5).unwrap();
    assert_eq!(status(&snap(), a, c), Some(RelationStatus::Suggested));

    // 上限 5：满了只有更有把握的才替换最弱的那条。
    suggest(d, 0.3).unwrap();
    suggest(e, 0.4).unwrap();
    suggest(f, 0.6).unwrap();
    assert!(suggest(g, 0.2).is_err());
    let out: Value = suggest(g, 0.45).unwrap();
    assert_eq!(out["replaced"], json!(d));
    let s = snap();
    assert_eq!(status(&s, a, d), None);
    assert_eq!(s.relations.iter().filter(|r| r.from == a && r.status == RelationStatus::Suggested).count(), 5);

    // 写进 frontmatter 再读回：状态和来源都在。
    let rels = s.relations.clone();
    drop(engine);
    let engine = open(&dir);
    assert_eq!(engine.store().snapshot().relations, rels);
    let src = engine.store().snapshot().relations.iter().find(|r| r.from == a && r.to == g).unwrap().source.clone().unwrap();
    assert_eq!((src.by, src.model.as_deref(), src.evidence.as_str()), (Actor::Ai, Some("test-model"), "同一件事"));
    drop(engine);

    // 旧的前缀写法：打开时转成 status: suggested，文件也改写成新格式。
    let path = dir.join("notes").join("B.md");
    let text = fs::read_to_string(&path).unwrap().replacen("title: \"B\"\n", &format!("title: \"B\"\nrelations:\n  - {{ type: suggested_related, to: {c} }}\n"), 1);
    fs::write(&path, text).unwrap();
    let engine = open(&dir);
    let s = engine.store().snapshot();
    assert!(s.relations.iter().any(|r| r.from == b && r.to == c && r.kind == RelationKind::Semantic("related".into()) && r.status == RelationStatus::Suggested));
    let now = fs::read_to_string(&path).unwrap();
    assert!(now.contains("status: suggested") && !now.contains("suggested_"));
    drop(engine);
    common::remove(dir);
}
