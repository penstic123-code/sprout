//! 手动弯线（design/line-bend.md）：bend 写进 SQLite 的布局表，重开知识库还在（往返），不写进 Markdown；撤销回到自动走线。
//! 放在 kb-cli 里是因为只有这里同时接着命令层和存储。

use std::{fs, path::Path, sync::Arc};

use kb_command::{Ctx, Engine};
use kb_domain::{Actor, Bend, RelationKind};
use kb_store::Vault;
use serde_json::json;

use crate::common;
use common::{remove, temp};

fn engine(dir: &Path) -> Engine {
    Engine::new(Arc::new(Vault::open(dir).unwrap()), kb_command::Settings::load(None).unwrap())
}

/// 两张卡、一条 supports，再弯它；返回 bend 那次操作的 id。
fn bent(e: &Engine, ctx: &Ctx) -> String {
    e.exec("create", json!({ "title": "甲" }), ctx).unwrap();
    e.exec("create", json!({ "title": "乙" }), ctx).unwrap();
    e.exec("connect", json!({ "from": "甲", "to": "乙", "type": "supports" }), ctx).unwrap();
    let out = e.exec("bend", json!({ "from": "甲", "to": "乙", "type": "supports", "at": [0.4, -0.3] }), ctx).unwrap();
    out["op"].as_str().unwrap().to_string()
}

fn notes_text(dir: &Path) -> String {
    fs::read_dir(dir.join("notes")).unwrap().map(|f| fs::read_to_string(f.unwrap().path()).unwrap()).collect()
}

#[test]
fn bend_round_trips() {
    let dir = temp("bend_rt");
    let before = {
        let e = engine(&dir);
        bent(&e, &Ctx::new(Actor::Cli));
        e.store().snapshot().bends.clone()
    };
    let snap = engine(&dir).store().snapshot();
    assert_eq!(snap.bends, before);
    let b = snap.bends.values().next().unwrap();
    assert_eq!((b.kind.clone(), b.at), (RelationKind::Semantic("supports".into()), [0.4, -0.3]));
    assert_eq!(b.id(), Bend::id_of(b.from, b.to, &b.kind));
    // 弯法是布局：笔记文件里没有它。
    assert!(!notes_text(&dir).contains("0.4"));
    remove(dir);
}

#[test]
fn bend_undoes() {
    let dir = temp("bend_undo");
    let e = engine(&dir);
    let ctx = Ctx::new(Actor::Cli);
    let op = bent(&e, &ctx);
    e.exec("undo", json!({ "op": op }), &ctx).unwrap();
    assert!(e.store().snapshot().bends.is_empty());
    e.exec("redo", json!({ "op": op }), &ctx).unwrap();
    assert_eq!(e.store().snapshot().bends.len(), 1);
    drop(e);
    remove(dir);
}
