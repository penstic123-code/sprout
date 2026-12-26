//! 删除和复制（浮条"⋯"、右键菜单、Delete 键）：删卡连线一起删、删区域卡留下、复制区域连里面的卡、都能一次撤销。
//! 聊天 AI 能删（主人 2026-11-27），MCP 的禁用名单挡着删。放在 kb-cli 里是因为只有这里同时接着命令层和存储。

use std::sync::Arc;

use kb_command::{Ctx, Engine};
use kb_domain::{Actor, Id, RelationKind, RelationStatus};
use kb_store::Vault;
use serde_json::{json, Value};

use crate::common;
use common::{remove, temp};

fn id(v: &Value, key: &str) -> Id {
    v[key].as_str().unwrap().parse().unwrap()
}

#[test]
fn delete_card_takes_its_edges_and_region_keeps_cards() {
    let dir = temp("delete");
    let e = Engine::new(Arc::new(Vault::open(&dir).unwrap()), kb_command::Settings::load(None).unwrap());
    let user = Ctx::new(Actor::User);
    let run = |name: &str, args: Value| e.exec(name, args, &user);
    for t in ["甲", "乙", "框"] {
        run("create", json!({ "title": t })).unwrap();
    }
    let a = id(&run("place", json!({ "node": "甲", "region": "板", "new": true, "pos": [0.0, 0.0] })).unwrap(), "instance");
    run("place", json!({ "node": "乙", "region": "板", "new": true, "pos": [400.0, 0.0] })).unwrap();
    let frame = id(&run("place", json!({ "node": "框", "region": "板", "new": true, "pos": [0.0, 900.0] })).unwrap(), "instance");
    run("connect", json!({ "from": "乙", "to": "甲", "type": "supports" })).unwrap();
    assert_eq!(e.store().snapshot().relations.len(), 1);

    // MCP 不能删（禁用名单），聊天 AI 能删（这里用户删，AI 删的整轮撤销见 kb-app ops.rs 的测试）。
    let mcp = Ctx { deny: kb_bridge::MCP_DENY.iter().map(|s| s.to_string()).collect(), ..Ctx::new(Actor::Mcp) };
    assert!(e.exec("delete", json!({ "instances": [a] }), &mcp).is_err());
    let done = run("delete", json!({ "instances": [a] })).unwrap();
    let snap = e.store().snapshot();
    assert!(snap.relations.is_empty(), "指向被删卡的线一起拿掉");
    assert!(snap.nodes.values().all(|n| n.title != "甲"));
    run("undo", json!({ "ops": [done["op"]] })).unwrap();
    assert_eq!(e.store().snapshot().relations.len(), 1, "撤销后线回来");

    // 把甲放进框里，再删框：甲留在原处（挂到上一层），框没了。
    run("move", json!({ "instance": a, "pos": [10.0, 10.0], "parent": frame })).unwrap();
    run("delete", json!({ "instances": [frame] })).unwrap();
    let snap = e.store().snapshot();
    let kept = snap.instances.iter().find(|i| i.id == a).expect("区域里的卡留下");
    assert_eq!(kept.parent, None);
    assert!(snap.nodes.values().all(|n| n.title != "框"));
    drop(e);
    remove(dir);
}

#[test]
fn duplicate_region_copies_its_cards() {
    let dir = temp("duplicate");
    let e = Engine::new(Arc::new(Vault::open(&dir).unwrap()), kb_command::Settings::load(None).unwrap());
    let user = Ctx::new(Actor::User);
    let run = |name: &str, args: Value| e.exec(name, args, &user);
    for t in ["甲", "框"] {
        run("create", json!({ "title": t })).unwrap();
    }
    let frame = id(&run("place", json!({ "node": "框", "region": "板", "new": true, "pos": [0.0, 0.0] })).unwrap(), "instance");
    let a = id(&run("place", json!({ "node": "甲", "region": "板", "new": true, "pos": [5.0, 5.0], "parent": frame })).unwrap(), "instance");
    let before = e.store().snapshot().instances.len();
    let done = run("duplicate", json!({ "instances": [frame], "offset": [24.0, 24.0] })).unwrap();
    let snap = e.store().snapshot();
    assert_eq!(snap.instances.len(), before * 2, "框和里面的卡各多一份");
    let copy = id(&json!({ "f": done["instances"][0] }), "f");
    let inside: Vec<_> = snap.instances.iter().filter(|i| i.parent == Some(copy)).collect();
    assert_eq!(inside.len(), 1);
    assert_eq!(inside[0].pos, [5.0, 5.0], "里面的卡用框里的局部坐标，不挪");
    assert_ne!(inside[0].id, a);
    run("undo", json!({ "ops": [done["op"]] })).unwrap();
    assert_eq!(e.store().snapshot().instances.len(), before);
    drop(e);
    remove(dir);
}

/// 删卡包：卡挂到上一层时，在别的主题下的包含关系原样留着（不当成用户拖动）；AI、MCP 不能删。
#[test]
fn deck_delete_keeps_other_containment_and_is_user_only() {
    let dir = temp("deck-delete");
    let e = Engine::new(Arc::new(Vault::open(&dir).unwrap()), kb_command::Settings::load(None).unwrap());
    let user = Ctx::new(Actor::User);
    let run = |name: &str, args: Value| e.exec(name, args, &user).unwrap();
    run("deck_create", json!({ "title": "包" }));
    for t in ["主题", "甲"] {
        run("create", json!({ "title": t }));
    }
    let deck = id(&run("place", json!({ "node": "包", "region": "板", "new": true, "pos": [0.0, 0.0] })), "instance");
    run("place", json!({ "node": "甲", "region": "板", "new": true, "pos": [5.0, 5.0], "parent": deck }));
    run("connect", json!({ "from": "主题", "to": "甲", "type": "child" }));
    assert!(e.exec("deck_delete", json!({ "deck": "包" }), &Ctx::new(Actor::Ai)).is_err());
    run("deck_delete", json!({ "deck": "包" }));
    let snap = e.store().snapshot();
    let theme = snap.nodes.values().find(|n| n.title == "主题").unwrap().id;
    let card = snap.nodes.values().find(|n| n.title == "甲").unwrap().id;
    assert!(snap.relations.iter().any(|r| r.from == theme && r.to == card && r.kind == RelationKind::Contains && r.status == RelationStatus::Confirmed), "别的主题下的包含关系还在");
    assert!(snap.instances.iter().any(|i| i.node == card && i.parent.is_none()), "卡挂到上一层");
    drop(e);
    remove(dir);
}
