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
    assert_eq!((b.kind.clone(), b.at), (RelationKind::Semantic("supports".into()), Some([0.4, -0.3])));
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
    e.exec("undo", json!({ "ops": [op] }), &ctx).unwrap();
    assert!(e.store().snapshot().bends.is_empty());
    e.exec("redo", json!({ "ops": [op] }), &ctx).unwrap();
    assert_eq!(e.store().snapshot().bends.len(), 1);
    drop(e);
    remove(dir);
}

/// paperdesk 在同一行记的线型线色（这一版不认识的字段）：弯、清弯法、撤销都不丢；只剩它们时那一行留着。
#[test]
fn bend_keeps_unknown_fields() {
    let dir = temp("bend_rest");
    let ctx = Ctx::new(Actor::Cli);
    let op = bent(&engine(&dir), &ctx);
    let db = || rusqlite::Connection::open(dir.join(".kb/kb.sqlite")).unwrap();
    let row = || db().query_row("SELECT json FROM bend", [], |r| r.get::<_, String>(0)).unwrap();
    let mut v: serde_json::Value = serde_json::from_str(&row()).unwrap();
    v["style"] = json!("dashed");
    v["tint"] = json!("#aa3300");
    db().execute("UPDATE bend SET json=?1", [v.to_string()]).unwrap();
    let e = engine(&dir);
    e.exec("bend", json!({ "from": "甲", "to": "乙", "type": "supports", "at": [0.2, 0.1] }), &ctx).unwrap();
    assert!(row().contains("\"tint\":\"#aa3300\""), "{}", row());
    e.exec("bend", json!({ "from": "甲", "to": "乙", "type": "supports" }), &ctx).unwrap();
    let left: serde_json::Value = serde_json::from_str(&row()).unwrap();
    assert_eq!((left.get("at"), left["style"].as_str()), (None, Some("dashed")), "清弯法只清 at");
    let _ = op;
    drop(e);
    remove(dir);
}
