//! 写板的命令按白板地址认板（design/ai-demo.md「目标白板」，kb-command target.rs）：独立地图叫名字就落进那张地图的框里；
//! 认不出的名字报错、什么都不建（以前会在主地图上顺手建一块同名区域，卡就跑到主地图上去了）。

use std::sync::Arc;

use kb_command::{Ctx, Engine};
use kb_domain::Actor;
use kb_store::Vault;
use serde_json::json;

use crate::common::{remove, temp};

#[test]
fn place_by_map_name_lands_in_the_map_and_unknown_name_errors() {
    let dir = temp("board_target");
    let e = Engine::new(Arc::new(Vault::open(&dir).unwrap()), kb_command::Settings::load(None).unwrap());
    let ctx = Ctx::new(Actor::Ai);
    e.exec("batch", json!({ "commands": [{ "name": "create", "args": { "title": "主板上的卡" } }, { "name": "place", "args": { "node": "$0", "region": "main", "pos": [0.0, 0.0] } }] }), &ctx).unwrap();
    let map: kb_domain::Id = e.exec("map", json!({ "new": true, "title": "另一张地图" }), &ctx).unwrap()["frame"].as_str().unwrap().parse().unwrap();
    e.exec("create", json!({ "title": "地图上的卡" }), &ctx).unwrap();
    let inst: kb_domain::Id = e.exec("place", json!({ "node": "地图上的卡", "region": "另一张地图" }), &ctx).unwrap()["instance"].as_str().unwrap().parse().unwrap();
    let snap = e.store().snapshot();
    let i = snap.instance(inst).unwrap();
    assert_eq!(i.parent, Some(map), "叫地图的名字就落进地图的框里");
    assert_eq!(kb_domain::board::map_of(&snap, i), Some(map));

    let regions = snap.regions.len();
    e.exec("create", json!({ "title": "没处放的卡" }), &ctx).unwrap();
    assert!(e.exec("place", json!({ "node": "没处放的卡", "region": "没有这块" }), &ctx).is_err(), "认不出的白板名要报错");
    let after = e.store().snapshot();
    assert_eq!(after.regions.len(), regions, "认不出的名字不建区域");
    assert!(after.instances.len() == snap.instances.len(), "也不摆卡");
    drop(e);
    remove(dir);
}
