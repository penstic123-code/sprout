//! 收集盒里的整块白板拖到另一块白板上（design/inbox.md 第 4 节）：摆的是它本身——卡不多出实例、子白板和排版都在、原区域没了；一次撤销全回去。

use std::{path::Path, sync::Arc};

use kb_command::{Ctx, Engine};
use kb_domain::Actor;
use kb_store::Vault;
use serde_json::json;

use crate::common::{remove, temp};

fn engine(dir: &Path) -> Engine {
    Engine::new(Arc::new(Vault::open(dir).unwrap()), kb_command::Settings::load(None).unwrap())
}

#[test]
fn nest_board_moves_the_board_itself() {
    let dir = temp("nest_board");
    let e = engine(&dir);
    let ctx = Ctx::new(Actor::Cli);
    let out = e.exec("keep", json!({ "turns": [{ "ask": "甲" }, { "ask": "乙" }], "to": "board", "name": "材料" }), &ctx).unwrap();
    let board = out["region"].as_str().unwrap().to_string();
    let before = e.store().snapshot();
    let kids = before.instances.iter().filter(|i| i.region.to_string() == board).count();
    let op = e.exec("nest_board", json!({ "board": board, "pos": [100.0, 100.0] }), &ctx).unwrap()["op"].as_str().unwrap().to_string();
    let s = e.store().snapshot();
    assert!(!s.regions.keys().any(|r| r.to_string() == board), "原区域没了");
    assert_eq!(s.instances.len(), before.instances.len() + 1, "只多了框，卡没有第二个实例");
    let frame = s.instances.iter().find(|i| s.nodes[&i.node].title == "材料").unwrap();
    assert_eq!(s.instances.iter().filter(|i| i.parent == Some(frame.id)).count(), kids);
    for i in before.instances.iter() {
        assert_eq!(s.instance(i.id).unwrap().pos, i.pos, "排版不变");
    }
    e.exec("undo", json!({ "op": op }), &ctx).unwrap();
    let back = e.store().snapshot();
    assert_eq!((back.instances.clone(), back.regions.clone()), (before.instances.clone(), before.regions.clone()));
    drop(e);
    remove(dir);
}
