//! 嵌套空间的数据规则（design/space-build.md 一条不变式）：接受主题后成员换了父级、位置在框里不重叠，撤销一次全回去；
//! 合并一张有子实例的枢纽卡不失败；connect 包含关系当场收进框，再 settle 没有要动的。

use std::sync::Arc;

use kb_command::{Ctx, Engine};
use kb_domain::{Actor, Id, Snapshot, Store};
use kb_store::Vault;
use serde_json::{json, Value};

use crate::common;

fn id(v: &Value, k: &str) -> Id {
    v[k].as_str().unwrap().parse().unwrap()
}

fn card(e: &Engine, title: &str, at: [f64; 2]) -> (Id, Id) {
    let u = Ctx::new(Actor::User);
    let n = id(&e.exec("create", json!({ "title": title, "body": title, "status": "confirmed" }), &u).unwrap(), "id");
    let i = id(&e.exec("place", json!({ "node": n.to_string(), "pos": at }), &u).unwrap(), "instance");
    (n, i)
}

fn inst(s: &Snapshot, i: Id) -> kb_domain::Instance {
    s.instances.iter().find(|x| x.id == i).unwrap().clone()
}

#[test]
fn topic_nests_members_undo_restores_and_merge_with_children_works() {
    let dir = common::temp("nest");
    let vault = Arc::new(Vault::open(&dir).unwrap());
    let e = Engine::new(vault.clone(), kb_command::Settings::load(None).unwrap());
    let u = Ctx::new(Actor::User);
    let cards: Vec<(Id, Id)> = (0..4).map(|k| card(&e, &format!("卡{k}"), [k as f64 * 40.0, 0.0])).collect();
    let before = vault.snapshot();

    let t = e.exec("propose_topic", json!({ "title": "主题", "summary": "s", "members": cards.iter().map(|c| c.0.to_string()).collect::<Vec<_>>() }), &u).unwrap();
    let topic = id(&t, "id");
    let s = vault.snapshot();
    let frame = s.instances.iter().find(|i| i.node == topic).unwrap().clone();
    assert!(frame.parent.is_none());
    let members: Vec<_> = cards.iter().map(|c| inst(&s, c.1)).collect();
    assert!(members.iter().all(|m| m.parent == Some(frame.id)), "成员都收进了主题框");
    for (a, x) in members.iter().enumerate() {
        for y in &members[a + 1..] {
            assert!((x.pos[0] - y.pos[0]).abs() >= 260.0 || (x.pos[1] - y.pos[1]).abs() >= 240.0, "框里的卡不重叠：{:?} {:?}", x.pos, y.pos);
        }
    }
    // 再 settle：没有要动的。
    let r = e.exec("settle", json!({}), &u).unwrap();
    assert!(r.get("op").is_none(), "settle 应当没有改动");

    // 撤销一次全回去（实例位置、父级、包含关系）。
    e.exec("undo", json!({ "op": t["op"] }), &u).unwrap();
    let after = vault.snapshot();
    assert_eq!(format!("{:?}", before.instances), format!("{:?}", after.instances));
    assert_eq!(before.relations.len(), after.relations.len());

    // 合并一张有子实例的枢纽卡：不失败，子实例改挂。
    let (g, gi) = card(&e, "组", [600.0, 0.0]);
    let (h, _) = card(&e, "另一组", [900.0, 0.0]);
    let (c, ci) = card(&e, "孩子", [0.0, 400.0]);
    e.exec("connect", json!({ "from": g.to_string(), "to": c.to_string(), "type": "child" }), &u).unwrap();
    assert_eq!(inst(&vault.snapshot(), ci).parent, Some(gi), "connect 包含关系当场收进框");
    e.exec("merge", json!({ "keep": h.to_string(), "drop": g.to_string() }), &u).unwrap();
    let s = vault.snapshot();
    let child = inst(&s, ci);
    assert!(child.parent.is_some_and(|p| s.instances.iter().any(|i| i.id == p)), "孩子挂在还在的实例里");

    // 拖出到根空间：两个容器都包含它，拖出后不再属于任何框，settle 也不把它拉回去。
    let (a, _) = card(&e, "甲", [0.0, 900.0]);
    let (b, _) = card(&e, "乙", [400.0, 900.0]);
    let (x, xi) = card(&e, "丙", [0.0, 1300.0]);
    for f in [a, b] {
        e.exec("connect", json!({ "from": f.to_string(), "to": x.to_string(), "type": "child" }), &u).unwrap();
    }
    assert!(inst(&vault.snapshot(), xi).parent.is_some());
    e.exec("move", json!({ "instance": xi.to_string(), "pos": [900.0, 900.0], "parent": "root" }), &u).unwrap();
    e.exec("settle", json!({}), &u).unwrap();
    let s = vault.snapshot();
    assert!(inst(&s, xi).parent.is_none(), "拖出去就留在根空间");
    assert!(!s.relations.iter().any(|r| r.to == x && r.kind == kb_domain::RelationKind::Contains), "出了框不属于任何框");
}

/// 框长大只推同一块白板上的兄弟（别的白板上同一位置的卡不动）；框里的主题能把外层框里的成员收进来（取最深的容器）。
#[test]
fn growing_frame_pushes_only_its_board_and_inner_topic_collects() {
    let dir = common::temp("nest-board");
    let vault = Arc::new(Vault::open(&dir).unwrap());
    let e = Engine::new(vault.clone(), kb_command::Settings::load(None).unwrap());
    let u = Ctx::new(Actor::User);
    let (f, fi) = card(&e, "框", [0.0, 0.0]);
    let (_, bi) = card(&e, "邻居", [295.0, 0.0]);
    let n = id(&e.exec("create", json!({ "title": "别处", "body": "别处", "status": "confirmed" }), &u).unwrap(), "id");
    let zi = id(&e.exec("place", json!({ "node": n.to_string(), "region": "别的白板", "pos": [295.0, 0.0] }), &u).unwrap(), "instance");
    let kids: Vec<(Id, Id)> = (0..3).map(|k| card(&e, &format!("子{k}"), [0.0, 2000.0 + k as f64 * 400.0])).collect();
    for (c, _) in &kids {
        e.exec("connect", json!({ "from": f.to_string(), "to": c.to_string(), "type": "child" }), &u).unwrap();
    }
    let s = vault.snapshot();
    assert!(kids.iter().all(|k| inst(&s, k.1).parent == Some(fi)));
    assert_ne!(inst(&s, bi).pos, [295.0, 0.0], "同一块白板上的邻居被推开");
    assert_eq!(inst(&s, zi).pos, [295.0, 0.0], "别的白板上的卡不动");

    // 框里的主题 t 收成员：成员已在外层框 f 里，f 和 t 都包含它，取更深的 t。
    let (t, ti) = card(&e, "里层", [0.0, 4000.0]);
    e.exec("connect", json!({ "from": f.to_string(), "to": t.to_string(), "type": "child" }), &u).unwrap();
    assert_eq!(inst(&vault.snapshot(), ti).parent, Some(fi));
    e.exec("connect", json!({ "from": t.to_string(), "to": kids[0].0.to_string(), "type": "child" }), &u).unwrap();
    assert_eq!(inst(&vault.snapshot(), kids[0].1).parent, Some(ti), "收进更深的框");
    assert!(e.exec("settle", json!({}), &u).unwrap().get("op").is_none(), "再 settle 没有要动的");
}

/// 在框里画一笔：笔迹记在这个框的空间里、点原样是局部坐标；重开知识库位置不变，撤销还原；没有 parent 的旧数据读成根空间。
#[test]
fn stroke_drawn_in_frame_keeps_parent_and_points_and_undoes() {
    let dir = common::temp("nest-stroke");
    let open = || Arc::new(Vault::open(&dir).unwrap());
    let vault = open();
    let e = Engine::new(vault.clone(), kb_command::Settings::load(None).unwrap());
    let u = Ctx::new(Actor::User);
    let (f, fi) = card(&e, "框", [0.0, 0.0]);
    let (c, _) = card(&e, "子", [0.0, 2000.0]);
    e.exec("connect", json!({ "from": f.to_string(), "to": c.to_string(), "type": "child" }), &u).unwrap();
    let points = json!([[10.0, 20.0, 1.0], [30.0, 40.0, 0.5], [50.0, 25.0, 1.0]]);
    let r = e.exec("draw", json!({ "parent": fi.to_string(), "points": points }), &u).unwrap();
    let (sid, op) = (id(&r, "stroke"), r["op"].clone());
    drop(e);
    drop(vault);

    let vault = open();
    let s = vault.snapshot();
    let stroke = &s.strokes[&sid];
    assert_eq!(stroke.parent, Some(fi));
    assert_eq!(stroke.points, vec![[10.0, 20.0, 1.0], [30.0, 40.0, 0.5], [50.0, 25.0, 1.0]]);
    let e = Engine::new(vault.clone(), kb_command::Settings::load(None).unwrap());
    e.exec("undo", json!({ "op": op }), &u).unwrap();
    assert!(vault.snapshot().strokes.is_empty());

    let old: kb_domain::Stroke = serde_json::from_str(&format!(r#"{{"id":"{sid}","region":"{}","tool":"pen","points":[]}}"#, stroke.region)).unwrap();
    assert_eq!(old.parent, None);
    drop(e);
    drop(vault);
    common::remove(dir);
}

/// 框被 merge 掉：里面的笔迹和组件改挂到祖父空间（这里是根空间），点按两个空间的几何换算，撤销一次全还原。
#[test]
fn merging_frame_rehomes_its_strokes_and_undo_restores() {
    let dir = common::temp("nest-orphan");
    let vault = Arc::new(Vault::open(&dir).unwrap());
    let e = Engine::new(vault.clone(), kb_command::Settings::load(None).unwrap());
    let u = Ctx::new(Actor::User);
    let (f, fi) = card(&e, "框", [500.0, 300.0]);
    let (c, _) = card(&e, "子", [0.0, 2000.0]);
    let (g, _) = card(&e, "留下", [3000.0, 3000.0]);
    e.exec("connect", json!({ "from": f.to_string(), "to": c.to_string(), "type": "child" }), &u).unwrap();
    let r = e.exec("draw", json!({ "parent": fi.to_string(), "points": [[10.0, 20.0, 1.0], [30.0, 40.0, 1.0]] }), &u).unwrap();
    let sid = id(&r, "stroke");
    let before = vault.snapshot().strokes[&sid].clone();
    let m = e.exec("merge", json!({ "keep": g.to_string(), "drop": f.to_string() }), &u).unwrap();
    let s = vault.snapshot();
    let moved = &s.strokes[&sid];
    assert_eq!(moved.parent, None, "框没了，笔迹挂到根空间");
    assert_ne!(moved.points[0], before.points[0], "坐标按几何换算到根空间");
    e.exec("undo", json!({ "op": m["op"] }), &u).unwrap();
    assert_eq!(vault.snapshot().strokes[&sid], before);
    drop(e);
    drop(vault);
    common::remove(dir);
}

#[test]
fn connect_and_suggest_reject_self_loops_and_child_notes() {
    let dir = common::temp("nest_rules");
    let vault = Arc::new(Vault::open(&dir).unwrap());
    let e = Engine::new(vault, kb_command::Settings::load(None).unwrap());
    let u = Ctx::new(Actor::User);
    let (a, _) = card(&e, "甲", [0.0, 0.0]);
    let (b, _) = card(&e, "乙", [40.0, 0.0]);
    let (a, b) = (a.to_string(), b.to_string());
    assert!(e.exec("connect", json!({ "from": a, "to": a, "type": "supports" }), &u).is_err());
    assert!(e.exec("suggest", json!({ "from": a, "to": a, "type": "supports" }), &u).is_err());
    assert!(e.exec("connect", json!({ "from": a, "to": b, "type": "child", "note": "说明" }), &u).is_err());
    assert!(e.exec("connect", json!({ "from": a, "to": b, "type": "child" }), &u).is_ok());
    assert!(e.exec("connect", json!({ "from": b, "to": a, "type": "child" }), &u).is_err());
}

/// 同一批里新建的带尺寸实例收进框：用它自己的尺寸找空处，不和兄弟卡叠（快照里还没有它，不能退回一个槽）。
#[test]
fn new_sized_instance_follows_into_frame_without_overlap() {
    let dir = common::temp("nest-sized");
    let vault = Arc::new(Vault::open(&dir).unwrap());
    let e = Engine::new(vault.clone(), kb_command::Settings::load(None).unwrap());
    let u = Ctx::new(Actor::User);
    let (f, _) = card(&e, "框", [0.0, 0.0]);
    let (c, ci) = card(&e, "兄弟", [0.0, 2000.0]);
    e.exec("connect", json!({ "from": f.to_string(), "to": c.to_string(), "type": "child" }), &u).unwrap();
    let n = id(&e.exec("create", json!({ "title": "新", "body": "新", "status": "confirmed" }), &u).unwrap(), "id");
    e.exec("connect", json!({ "from": f.to_string(), "to": n.to_string(), "type": "child" }), &u).unwrap();
    let size = [800.0, 600.0];
    let ni = id(&e.exec("place", json!({ "node": n.to_string(), "pos": [5000.0, 5000.0], "size": size }), &u).unwrap(), "instance");
    let s = vault.snapshot();
    let (a, b) = (inst(&s, ni), inst(&s, ci));
    assert_eq!(a.parent, b.parent, "新实例收进了同一个框");
    assert!(a.parent.is_some());
    let slot = [260.0, 240.0];
    assert!((a.pos[0] - b.pos[0]).abs() >= (size[0] + slot[0]) / 2.0 || (a.pos[1] - b.pos[1]).abs() >= (size[1] + slot[1]) / 2.0, "不和兄弟重叠：{:?} {:?}", a.pos, b.pos);
    drop(e);
    drop(vault);
    common::remove(dir);
}
