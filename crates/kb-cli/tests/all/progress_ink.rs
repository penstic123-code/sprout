//! 进度更新、笔迹可撤销（roadmap P5 包 ②③ 的退出条件）。放在 kb-cli 里是因为只有这里同时接着命令层和存储。

use std::sync::Arc;

use kb_command::{Ctx, Engine};
use kb_domain::{progress::Progress, Actor, Id};
use kb_store::Vault;
use serde_json::{json, Value};

use crate::common;
use common::{remove, temp};

#[test]
fn progress_update_undoes() {
    let dir = temp("progress");
    let e = Engine::new(Arc::new(Vault::open(&dir).unwrap()), kb_command::Settings::load(None).unwrap());
    let ctx = Ctx::new(Actor::Ai);
    let run = |name: &str, args: Value| e.exec(name, args, &ctx);
    run("create", json!({ "title": "甲" })).unwrap();
    run("place", json!({ "node": "甲", "region": "板", "new": true, "pos": [0.0, 0.0] })).unwrap();
    let made = run("update_progress", json!({ "title": "反向传播", "track": "learning", "region": "板", "state": "introduced", "evidence_kind": "message", "evidence": "讲过一遍" })).unwrap();
    let id: Id = made["component"].as_str().unwrap().parse().unwrap();
    let state = |e: &Engine| e.store().snapshot().components.get(&id).map(|c| serde_json::from_str::<Progress>(&c.data).unwrap());

    // AI 讲过不能推到已验证。
    assert!(run("update_progress", json!({ "component": id, "state": "verified", "evidence_kind": "message", "evidence": "又讲了一遍" })).is_err());
    let up = run("update_progress", json!({ "component": id, "state": "practicing", "done": 2, "total": 5, "evidence_kind": "self_report", "evidence": "做了两节" })).unwrap();
    let p = state(&e).unwrap();
    assert_eq!((p.done, p.total, p.evidence.len()), (Some(2), Some(5), 2));

    // 撤销只归用户（命令 traits 的 user_only）。
    let user = Ctx::new(Actor::User);
    e.exec("undo", json!({ "ops": [up["op"]] }), &user).unwrap();
    let p = state(&e).unwrap();
    assert_eq!((p.done, p.evidence.len()), (None, 1));
    e.exec("undo", json!({ "ops": [made["op"]] }), &user).unwrap();
    assert!(state(&e).is_none());
    drop(e);
    remove(dir);
}

#[test]
fn strokes_undo() {
    let dir = temp("strokes");
    let e = Engine::new(Arc::new(Vault::open(&dir).unwrap()), kb_command::Settings::load(None).unwrap());
    let ctx = Ctx::new(Actor::User);
    let run = |name: &str, args: Value| e.exec(name, args, &ctx);
    run("create", json!({ "title": "甲" })).unwrap();
    let placed = run("place", json!({ "node": "甲", "region": "板", "new": true, "pos": [0.0, 0.0] })).unwrap();
    let region = placed["region"].clone();
    let drawn = run("draw", json!({ "region": region, "tool": "pen", "points": [[-50.0, 0.0, 1.0], [0.0, -50.0, 0.5], [50.0, 0.0, 1.0]], "members": [placed["instance"]] })).unwrap();
    let id: Id = drawn["stroke"].as_str().unwrap().parse().unwrap();
    let has = |e: &Engine| e.store().snapshot().strokes.contains_key(&id);
    assert!(has(&e));
    assert_eq!(e.store().snapshot().strokes[&id].anchor, Some([0.0, 0.0, 0.0, 0.0]));

    let erased = run("erase", json!({ "strokes": [id] })).unwrap();
    assert!(!has(&e));
    run("undo", json!({ "ops": [erased["op"]] })).unwrap();
    assert!(has(&e));
    run("undo", json!({ "ops": [drawn["op"]] })).unwrap();
    assert!(!has(&e));
    drop(e);
    // 重新打开：撤销后的状态落在库里。
    let v = Vault::open(&dir).unwrap();
    assert!(kb_domain::Store::snapshot(&v).strokes.is_empty());
    drop(v);
    remove(dir);
}
