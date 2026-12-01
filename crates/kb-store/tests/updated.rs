//! 卡的 `updated` 键：改动让它前进、按它排序；派生表丢了重开后值一样；撤销是一条新操作，所以撤销也让它前进。
//! 注意：删 kb.sqlite 的话 op_log 一起没了，值无从重算；重建靠的是派生版本键升级。

mod common;

use std::sync::Arc;

use common::*;
use kb_command::{Ctx, Engine, Settings};
use kb_domain::{Actor, Id, Store};
use kb_store::Vault;
use serde_json::{json, Value};

fn id(v: &Value) -> Id {
    v["id"].as_str().unwrap().parse().unwrap()
}

/// 按 `updated` 从新到旧排出来的标题。
fn recent(e: &Engine) -> Vec<String> {
    let out = e.exec("query", json!({ "sort": [{ "key": "updated", "desc": true }] }), &Ctx::new(Actor::Cli)).unwrap();
    out["cards"].as_array().unwrap().iter().map(|c| c["title"].as_str().unwrap().to_string()).collect()
}

#[test]
fn updated_follows_edits_rebuilds_and_undo_moves_forward() {
    let dir = temp("updated");
    let vault = Arc::new(Vault::open(&dir).unwrap());
    let e = Engine::new(vault.clone(), Settings::load(None).unwrap());
    let cli = Ctx::new(Actor::Cli);
    let [a, b, c] = ["甲", "乙", "丙"].map(|t| id(&e.exec("create", json!({ "title": t }), &cli).unwrap()));
    assert_eq!(recent(&e), ["丙", "乙", "甲"]);

    let edit = e.exec("set_property", json!({ "node": a.to_string(), "key": "mood", "value": "好" }), &cli).unwrap();
    assert_eq!(recent(&e), ["甲", "丙", "乙"]);
    let u = |v: &Vault, x: Id| v.snapshot().updated[&x];
    assert_eq!(u(&vault, a), vault.snapshot().rev, "最新一次操作改的是它");
    assert!(u(&vault, a) > u(&vault, c) && u(&vault, c) > u(&vault, b));
    let want = (u(&vault, a), u(&vault, b), u(&vault, c));

    // 派生表丢了（版本键回到 7）：重开后从 op_log 算出一样的值。
    drop((e, vault));
    let conn = rusqlite::Connection::open(dir.join(".kb/kb.sqlite")).unwrap();
    conn.execute_batch("UPDATE meta SET v=7 WHERE k='derived';").unwrap();
    drop(conn);
    let vault = Arc::new(Vault::open(&dir).unwrap());
    let e = Engine::new(vault.clone(), Settings::load(None).unwrap());
    assert_eq!((u(&vault, a), u(&vault, b), u(&vault, c)), want);

    // 撤销是新操作：甲的值前进到撤销那一版，仍是最新的，不退回改之前。
    e.exec("undo", json!({ "ops": [edit["op"]] }), &cli).unwrap();
    assert_eq!(u(&vault, a), vault.snapshot().rev);
    assert!(u(&vault, a) > want.0);
    assert_eq!(recent(&e), ["甲", "丙", "乙"]);

    // 撤销后再重建，值不变。
    let now = u(&vault, a);
    drop((e, vault));
    let conn = rusqlite::Connection::open(dir.join(".kb/kb.sqlite")).unwrap();
    conn.execute_batch("UPDATE meta SET v=7 WHERE k='derived';").unwrap();
    drop(conn);
    assert_eq!(Vault::open(&dir).unwrap().snapshot().updated[&a], now);
}

/// 别的分支（如 paperdesk）往 op_log 写了本分支不认识的状态值（trashed）：派生表重建时照常打开、不崩溃。
#[test]
fn updated_refill_ignores_unknown_status_variants() {
    let dir = temp("updated-trashed");
    let vault = Arc::new(Vault::open(&dir).unwrap());
    let e = Engine::new(vault.clone(), Settings::load(None).unwrap());
    let a = id(&e.exec("create", json!({ "title": "甲" }), &Ctx::new(Actor::Cli)).unwrap());
    drop((e, vault));

    let conn = rusqlite::Connection::open(dir.join(".kb/kb.sqlite")).unwrap();
    let forward = json!([{ "Note": { "before": null, "after": { "node": { "id": a.to_string(), "status": "trashed" } } } }]).to_string();
    conn.execute("INSERT INTO op_log VALUES(99,'op-pd','user',NULL,NULL,'done',?1,'')", [forward]).unwrap();
    conn.execute_batch("UPDATE meta SET v=11 WHERE k='derived';").unwrap();
    drop(conn);

    let vault = Vault::open(&dir).unwrap();
    assert_eq!(vault.snapshot().updated[&a], 99);
    drop(vault);
    let _ = std::fs::remove_dir_all(&dir);
}
