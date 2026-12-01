//! 让开（design/map.md 第 8 节）：区域压着兄弟，`make_room` 把兄弟往外推开，一次撤销全回去；
//! `place` 不给坐标时自己排在空处（不压已有的）。

use std::sync::Arc;

use kb_command::{Ctx, Engine};
use kb_domain::{Actor, Id};
use kb_store::Vault;
use serde_json::{json, Value};

use crate::common::{remove, temp};

fn card(e: &Engine, ctx: &Ctx, title: &str, args: Value) -> Id {
    let mut place = json!({ "node": "$0", "region": "main" });
    place.as_object_mut().unwrap().extend(args.as_object().unwrap().clone());
    let out = e.exec("batch", json!({ "commands": [{ "name": "create", "args": { "title": title } }, { "name": "place", "args": place }] }), ctx).unwrap();
    out["results"][1]["instance"].as_str().unwrap().parse().unwrap()
}

#[test]
fn make_room_pushes_siblings_apart_and_undoes_in_one_step() {
    let dir = temp("make_room");
    let e = Engine::new(Arc::new(Vault::open(&dir).unwrap()), kb_command::Settings::load(None).unwrap());
    let ctx = Ctx::new(Actor::User);
    let (a, b) = (card(&e, &ctx, "甲", json!({ "pos": [0.0, 0.0] })), card(&e, &ctx, "乙", json!({ "pos": [100.0, 0.0] })));
    let before = e.store().snapshot();
    let out = e.exec("make_room", json!({ "frame": a.to_string() }), &ctx).unwrap();
    let s = e.store().snapshot();
    let (pa, pb) = (s.instance(a).unwrap(), s.instance(b).unwrap());
    assert_eq!(pa.pos, [0.0, 0.0], "让开的这块不动");
    assert!(pb.pos[0] - pa.pos[0] >= e.settings().space.slot[0], "乙被推到甲外面：{:?}", pb.pos);
    e.exec("undo", json!({ "ops": [out["op"]] }), &ctx).unwrap();
    assert_eq!(format!("{:?}", e.store().snapshot().instances), format!("{:?}", before.instances), "一次撤销全回去");
    // 没压着：什么也不做。
    let far = card(&e, &ctx, "丙", json!({ "pos": [5000.0, 0.0] }));
    let calm = e.exec("make_room", json!({ "frame": far.to_string() }), &ctx).unwrap();
    assert_eq!(calm["moved"], 0);
    drop(e);
    remove(dir);
}

#[test]
fn place_without_pos_lands_in_free_space() {
    let dir = temp("place_auto");
    let e = Engine::new(Arc::new(Vault::open(&dir).unwrap()), kb_command::Settings::load(None).unwrap());
    let ctx = Ctx::new(Actor::Ai);
    let first = card(&e, &ctx, "甲", json!({ "pos": [0.0, 0.0] }));
    let second = card(&e, &ctx, "乙", json!({}));
    let s = e.store().snapshot();
    let (p, q) = (s.instance(first).unwrap(), s.instance(second).unwrap());
    let slot = e.settings().space.slot;
    assert!((p.pos[0] - q.pos[0]).abs() >= slot[0] || (p.pos[1] - q.pos[1]).abs() >= slot[1], "新卡没压着已有的：{:?} {:?}", p.pos, q.pos);
    drop(e);
    remove(dir);
}
