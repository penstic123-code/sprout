//! connect 的 note 写空字符串 = 清掉线上的说明；撤销后说明回来。

use std::sync::Arc;

use kb_command::{Ctx, Engine};
use kb_domain::{Actor, Id, Snapshot, Store};
use kb_store::Vault;
use serde_json::{json, Value};

use crate::common;

fn card(e: &Engine, title: &str) -> Id {
    let v = e.exec("create", json!({ "title": title, "body": title, "status": "confirmed" }), &Ctx::new(Actor::User)).unwrap();
    v["id"].as_str().unwrap().parse().unwrap()
}

fn note(s: &Snapshot) -> Option<String> {
    s.relations.iter().find(|r| r.status == kb_domain::RelationStatus::Confirmed).and_then(|r| r.note.clone())
}

#[test]
fn empty_note_clears_and_undo_restores() {
    let dir = common::temp("note_clear");
    let vault = Arc::new(Vault::open(&dir).unwrap());
    let e = Engine::new(vault.clone(), kb_command::Settings::load(None).unwrap());
    let u = Ctx::new(Actor::User);
    let (a, b) = (card(&e, "甲"), card(&e, "乙"));
    let link = |note: Option<&str>| -> Value { e.exec("connect", json!({ "from": a.to_string(), "to": b.to_string(), "note": note }), &u).unwrap() };
    link(Some("因为"));
    assert_eq!(note(&vault.snapshot()).as_deref(), Some("因为"));
    let cleared = link(Some(""));
    assert_eq!(note(&vault.snapshot()), None);
    e.exec("undo", json!({ "ops": [cleared["op"]] }), &u).unwrap();
    assert_eq!(note(&vault.snapshot()).as_deref(), Some("因为"));
}
