//! 层次 z（design/map.md R5、第 11 节）：老库打开 z 为空、move 的 top / bottom 和撤销、重开库还在。

mod common;

use std::sync::Arc;

use common::*;
use kb_command::{Ctx, Engine};
use kb_domain::{Actor, Change, Component, Id, Instance, Region, Store};
use kb_store::Vault;
use serde_json::json;

const R: u128 = 9101;

fn seed(dir: &std::path::Path) -> Arc<Vault> {
    let vault = Arc::new(Vault::open(dir).unwrap());
    let region = Region { id: Id(R), name: "层".into(), bounds: [0.0, 0.0, 800.0, 600.0], style: None, page: None };
    vault.apply(op("r", vec![Change::Region { before: None, after: Some(region) }])).unwrap();
    for i in 1..=3u128 {
        let inst = Instance { id: Id(5000 + i), node: Id(i), region: Id(R), parent: None, pos: [i as f64, 0.0], size: None, style: None, pad: None, z: None };
        vault.apply(op(&format!("c{i}"), vec![create(note(i, "T", "", vec![])), Change::Instance { before: None, after: Some(inst) }])).unwrap();
    }
    let comp = Component { id: Id(5100), kind: "progress".into(), region: Id(R), parent: None, pos: [0.0, 0.0], size: None, data: "{}".into(), z: 0.0 };
    vault.apply(op("comp", vec![Change::Component { before: None, after: Some(comp) }])).unwrap();
    vault
}

fn z(v: &Vault, id: u128) -> Option<f64> {
    v.snapshot().instance(Id(id)).unwrap().z
}

#[test]
fn old_db_opens_with_empty_z() {
    let dir = temp("layer_old");
    drop(seed(&dir));
    // 老库：没有 z 列，也没有 instance_z 这个版本键（打开时由 schema.rs 加列）。
    let c = rusqlite::Connection::open(dir.join(".kb").join("kb.sqlite")).unwrap();
    c.execute_batch("ALTER TABLE instance DROP COLUMN z; DELETE FROM meta WHERE k='instance_z';").unwrap();
    drop(c);
    let vault = Arc::new(Vault::open(&dir).unwrap());
    assert!((1..=3).all(|i| z(&vault, 5000 + i).is_none()), "老库的 z 都是空");
    let e = Engine::new(vault.clone(), kb_command::Settings::load(None).unwrap());
    e.exec("move", json!({ "instance": Id(5001), "pos": [1.0, 0.0], "z": "top" }), &Ctx::new(Actor::Cli)).unwrap();
    assert_eq!(z(&vault, 5001), Some(1.0));
}

#[test]
fn move_top_bottom_and_undo() {
    let dir = temp("layer_move");
    let vault = seed(&dir);
    let e = Engine::new(vault.clone(), kb_command::Settings::load(None).unwrap());
    let ctx = Ctx::new(Actor::Cli);
    let go = |inst: u128, to: &str| e.exec("move", json!({ "instance": Id(inst), "pos": [9.0, 9.0], "z": to }), &ctx).unwrap()["op"].as_str().unwrap().to_string();

    // 已经在那一头：不改，z 不会只增不减。
    go(5100, "top");
    assert_eq!(vault.snapshot().components[&Id(5100)].z, 0.0);
    go(5001, "bottom");
    assert_eq!(z(&vault, 5001), None);

    go(5001, "top");
    assert_eq!(z(&vault, 5001), Some(1.0));
    go(5003, "bottom");
    assert_eq!(z(&vault, 5003), Some(-1.0));
    // 组件和卡共用一个序：组件 (0, 5100) 排在 (0, 5002) 之后，5002 放到最上就盖过它。
    let last = go(5002, "top");
    assert_eq!(z(&vault, 5002), Some(2.0));
    e.exec("undo", json!({ "ops": [last] }), &ctx).unwrap();
    assert_eq!(z(&vault, 5002), None);
    go(5002, "top");
    drop(e);
    drop(vault);
    let reopened = Vault::open(&dir).unwrap();
    assert_eq!((z(&reopened, 5001), z(&reopened, 5002)), (Some(1.0), Some(2.0)), "z 重开库还在");
}

/// move 只改层次（pos 给原位）：位置不变，一步一次撤销。
#[test]
fn bottom_is_one_undo_and_keeps_position() {
    let dir = temp("layer_undo");
    let vault = seed(&dir);
    let e = Engine::new(vault.clone(), kb_command::Settings::load(None).unwrap());
    let ctx = Ctx::new(Actor::Cli);
    let done = e.exec("move", json!({ "instance": Id(5003), "pos": [3.0, 0.0], "z": "bottom" }), &ctx).unwrap();
    assert_eq!((z(&vault, 5003), vault.snapshot().instance(Id(5003)).unwrap().pos), (Some(-1.0), [3.0, 0.0]));
    e.exec("undo", json!({ "ops": [done["op"].as_str().unwrap()] }), &ctx).unwrap();
    assert_eq!(z(&vault, 5003), None);
}
