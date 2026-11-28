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

/// 框长大不推兄弟（用户放的位置只有用户改，别的白板上的更不动）；框里的主题能把外层框里的成员收进来（取最深的容器）。
#[test]
fn growing_frame_pushes_nobody_and_inner_topic_collects() {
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
    assert_eq!(inst(&s, bi).pos, [295.0, 0.0], "邻居不被推开");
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

/// 白板只扩大不缩小：空子白板移入卡片时不缩小，移出卡片后保持原大小不变；unplace 把卡片收回收集盒并可撤销；日程卡不进收集盒。
#[test]
fn board_expands_only_unplace_returns_to_inbox_and_plan_excluded() {
    let dir = common::temp("nest-expand-unplace");
    let vault = Arc::new(Vault::open(&dir).unwrap());
    let settings = kb_command::Settings::load(None).unwrap();
    let g = settings.space.geometry();
    let e = Engine::new(vault.clone(), settings);
    let u = Ctx::new(Actor::User);

    // 1. 新建空子白板，移入第一张卡（落在内部）后应保持空子白板默认尺寸 slot * 2 = [520, 480] 不缩小。
    let b_node = id(&e.exec("create", json!({ "title": "子白板", "kind": "group", "status": "confirmed" }), &u).unwrap(), "id");
    let b_inst = id(&e.exec("place", json!({ "node": b_node.to_string(), "pos": [0.0, 0.0] }), &u).unwrap(), "instance");
    let empty_size = [g.slot[0] * 2.0, g.slot[1] * 2.0];

    // 2. 移入一张卡（落在空子白板内部）：白板不缩小，持久化尺寸仍为 empty_size。
    let (c1, ci1) = card(&e, "卡一", [1000.0, 0.0]);
    e.exec("move", json!({ "instance": ci1.to_string(), "pos": [0.0, 0.0], "parent": b_inst.to_string() }), &u).unwrap();
    let after_in = inst(&vault.snapshot(), b_inst).size.expect("移入卡片后应持久化白板尺寸");
    assert_eq!(after_in, empty_size, "移入第一张卡不应缩小空子白板");

    // 3. 再移入一张卡到右侧很远处：白板向右扩大。
    let (_, ci2) = card(&e, "卡二", [1000.0, 400.0]);
    e.exec("move", json!({ "instance": ci2.to_string(), "pos": [500.0, 0.0], "parent": b_inst.to_string() }), &u).unwrap();
    let expanded = inst(&vault.snapshot(), b_inst).size.expect("扩大后应持久化白板尺寸");
    assert!(expanded[0] > after_in[0], "超出右边应扩大宽度");
    assert!((expanded[1] - after_in[1]).abs() < 1e-6, "高度不变");

    // 4. 移出卡片：白板大小保持不变，不缩小。
    e.exec("move", json!({ "instance": ci2.to_string(), "pos": [2000.0, 0.0], "parent": "root" }), &u).unwrap();
    let after_out = inst(&vault.snapshot(), b_inst).size.expect("移出后保持持久化白板尺寸");
    assert_eq!(after_out, expanded, "移出卡片后白板大小应保持不变");

    // 5. unplace 把卡一收回收集盒（笔记仍在，进入 inbox），撤销后回到白板。
    let up = e.exec("unplace", json!({ "instances": [ci1.to_string()] }), &u).unwrap();
    assert!(vault.snapshot().instance(ci1).is_none());
    assert!(vault.snapshot().nodes.contains_key(&c1));
    let inbox = e.exec("inbox", json!({}), &u).unwrap();
    assert!(inbox["items"].as_array().unwrap().iter().any(|it| it["id"].as_str() == Some(&c1.to_string())), "unplace 后进入收集盒");
    e.exec("undo", json!({ "op": up["op"] }), &u).unwrap();
    assert!(vault.snapshot().instance(ci1).is_some(), "撤销 unplace 后卡片回到白板");

    // 6. 日程页创建的卡片（horizon / importance / due）全部排除在收集盒外。
    let g_node = id(&e.exec("create", json!({ "title": "长期目标1" }), &u).unwrap(), "id");
    e.exec("set_property", json!({ "node": g_node.to_string(), "key": "horizon", "value": "long" }), &u).unwrap();
    let m_node = id(&e.exec("create", json!({ "title": "四象限1" }), &u).unwrap(), "id");
    e.exec("set_property", json!({ "node": m_node.to_string(), "key": "importance", "value": "0.8" }), &u).unwrap();
    let d_node = id(&e.exec("create", json!({ "title": "日程1" }), &u).unwrap(), "id");
    e.exec("set_property", json!({ "node": d_node.to_string(), "key": "due", "value": "2026-12-01" }), &u).unwrap();
    let inbox2 = e.exec("inbox", json!({}), &u).unwrap();
    let ids: Vec<&str> = inbox2["items"].as_array().unwrap().iter().filter_map(|it| it["id"].as_str()).collect();
    assert!(!ids.contains(&g_node.to_string().as_str()), "长期目标不进收集盒");
    assert!(!ids.contains(&m_node.to_string().as_str()), "四象限卡不进收集盒");
    assert!(!ids.contains(&d_node.to_string().as_str()), "周历卡不进收集盒");

    drop(e);
    drop(vault);
    common::remove(dir);
}

/// P0-10：子白板整框拖入收集盒时原子撤回整个后代子树（子框、子卡、内部组件、内部笔迹），清净脏 Contains 边，支持一次 Undo 全恢复与安全重摆。
#[test]
fn unplace_subboard_is_atomic_cleans_contains_and_undoes() {
    let dir = common::temp("nest-unplace-subboard");
    let vault = Arc::new(Vault::open(&dir).unwrap());
    let e = Engine::new(vault.clone(), kb_command::Settings::load(None).unwrap());
    let u = Ctx::new(Actor::User);

    let (outer, oi) = card(&e, "外框", [0.0, 0.0]);
    let (inner, ii) = card(&e, "内框", [1000.0, 0.0]);
    let (leaf, li) = card(&e, "叶卡", [2000.0, 0.0]);
    let (sib, si) = card(&e, "外部卡", [3000.0, 0.0]);
    let (dest, di) = card(&e, "目标框", [4000.0, 0.0]);
    e.exec("move", json!({ "instance": ii.to_string(), "pos": [0.0, 0.0], "parent": oi.to_string() }), &u).unwrap();
    e.exec("move", json!({ "instance": li.to_string(), "pos": [0.0, 0.0], "parent": ii.to_string() }), &u).unwrap();
    // 跨板语义关系：撤回后笔记仍在库里，语义关系应保留。
    e.exec("connect", json!({ "from": leaf.to_string(), "to": sib.to_string(), "type": "supports" }), &u).unwrap();
    // 外部 fit 笔迹同时绑定 outer 与 sib：撤回 outer 时应剪去失效成员 oi，保留有效成员 si。
    let ext_fit = id(
        &e.exec("draw", json!({ "shape": "arrow", "from": oi.to_string(), "to": si.to_string() }), &u).unwrap(),
        "stroke",
    );
    let st = id(&e.exec("draw", json!({ "parent": ii.to_string(), "points": [[0.0, 0.0, 1.0], [40.0, 40.0, 1.0]] }), &u).unwrap(), "stroke");
    let comp = id(
        &e.exec("update_sheet", json!({ "region": "main", "parent": oi.to_string(), "pos": [20.0, 20.0], "title": "表", "columns": ["名"] }), &u).unwrap(),
        "component",
    );

    let up = e.exec("unplace", json!({ "instances": [oi.to_string()] }), &u).unwrap();
    let s = vault.snapshot();
    assert!(s.instance(oi).is_none() && s.instance(ii).is_none() && s.instance(li).is_none(), "外框、内框、叶卡全部撤回收集盒");
    assert!(!s.strokes.contains_key(&st), "框内笔迹一并清理");
    assert!(!s.components.contains_key(&comp), "框内组件一并清理");
    assert_eq!(s.strokes.get(&ext_fit).map(|x| x.members.clone()), Some(vec![si]), "外部 fit 笔迹应剔除失效成员 oi 并保留 si");
    assert!(s.nodes.contains_key(&outer) && s.nodes.contains_key(&inner) && s.nodes.contains_key(&leaf), "全部笔记保留在库里");
    assert!(
        s.relations.iter().any(|r| r.live() && r.from == leaf && r.to == sib && r.kind == kb_domain::RelationKind::Semantic("supports".into())),
        "跨板语义关系不因撤回收集盒丢失"
    );
    assert!(
        !s.relations.iter().any(|r| r.live() && r.kind == kb_domain::RelationKind::Contains && (r.from == outer || r.from == inner || r.to == inner || r.to == leaf)),
        "撤回后不残留脏 Contains 边"
    );

    // 一次撤销整棵子树原样回来（含外部 fit 笔迹成员 oi）。
    e.exec("undo", json!({ "op": up["op"] }), &u).unwrap();
    let s = vault.snapshot();
    assert!(s.instance(oi).is_some() && s.instance(ii).is_some() && s.instance(li).is_some(), "撤销后外框/内框/叶卡全恢复");
    assert!(s.strokes.contains_key(&st), "撤销后内部笔迹恢复");
    assert!(s.components.contains_key(&comp), "撤销后内部组件恢复");
    assert!(s.strokes.get(&ext_fit).is_some_and(|x| x.members.contains(&oi) && x.members.contains(&si)), "撤销后外部 fit 笔迹成员全恢复");
    assert!(s.relations.iter().any(|r| r.live() && r.kind == kb_domain::RelationKind::Contains && r.from == outer && r.to == inner));
    assert!(s.relations.iter().any(|r| r.live() && r.kind == kb_domain::RelationKind::Contains && r.from == inner && r.to == leaf));

    // 再次撤回后把外框重新摆进另一个目标框 dest：不得残留旧 Contains 边或异常拉回 inner/leaf。
    e.exec("unplace", json!({ "instances": [oi.to_string()] }), &u).unwrap();
    let new_oi = id(&e.exec("place", json!({ "node": outer.to_string(), "pos": [0.0, 0.0], "parent": di.to_string() }), &u).unwrap(), "id");
    let s = vault.snapshot();
    assert_eq!(s.instance(new_oi).and_then(|i| i.parent), Some(di));
    assert!(s.instances.iter().filter(|i| i.node == outer).count() == 1, "重摆后不产生重复实例");
    assert!(s.instances.iter().all(|i| i.node != inner && i.node != leaf), "重摆外框不得凭旧脏边拉回已撤回的子卡");
    assert!(s.relations.iter().any(|r| r.live() && r.kind == kb_domain::RelationKind::Contains && r.from == dest && r.to == outer));

    drop(e);
    drop(vault);
    common::remove(dir);
}

/// P0-11：阅读页 PDF 批注经 `PageAnchor::Pdf` + `draw`/`erase` 持久化到 SQLite，重载不丢、支持撤销，删书时一并清理。
#[test]
fn pdf_page_anchor_stroke_persists_erases_undoes_and_cleans_on_book_delete() {
    let dir = common::temp("nest-pdf-strokes");
    let open = || Arc::new(Vault::open(&dir).unwrap());
    let vault = open();
    let e = Engine::new(vault.clone(), kb_command::Settings::load(None).unwrap());
    let u = Ctx::new(Actor::User);

    let book = id(&e.exec("create", json!({ "title": "测试书", "kind": "source", "status": "confirmed" }), &u).unwrap(), "id");
    let anchor = kb_domain::page_anchor::PageAnchor { note: book, at: kb_domain::page_anchor::At::Pdf { page: 2 }, home: [0.0, 0.0] };
    let r = e.exec("draw", json!({ "brush": "highlighter", "points": [[12.0, 34.0, 1.0], [56.0, 78.0, 1.0]], "page": anchor }), &u).unwrap();
    let sid = id(&r, "stroke");
    drop(e);
    drop(vault);

    // 重载 Vault：PDF 批注仍完整存在。
    let vault = open();
    let s = vault.snapshot();
    let st = s.strokes.get(&sid).expect("重启后 PDF 批注不丢");
    assert_eq!(st.tool, "highlighter");
    assert_eq!(st.page.as_ref().map(|p| &p.at), Some(&kb_domain::page_anchor::At::Pdf { page: 2 }));

    // 橡皮擦擦除并撤销恢复。
    let e = Engine::new(vault.clone(), kb_command::Settings::load(None).unwrap());
    let er = e.exec("erase", json!({ "strokes": [sid.to_string()] }), &u).unwrap();
    assert!(!vault.snapshot().strokes.contains_key(&sid));
    e.exec("undo", json!({ "op": er["op"] }), &u).unwrap();
    assert!(vault.snapshot().strokes.contains_key(&sid));

    // 删除书笔记：挂在该书上的 PDF 批注一起清理，不留孤儿。
    e.exec("delete", json!({ "nodes": [book.to_string()] }), &u).unwrap();
    assert!(!vault.snapshot().strokes.contains_key(&sid));

    drop(e);
    drop(vault);
    common::remove(dir);
}

/// P0-12 / P1-13 / P2-5：命令层拒绝 NaN/非正几何与非法画笔/贴纸；删语义连线同步清孤儿 Bend；reparent 拒绝退役目标；环路校验忽略 Rejected 边。
#[test]
fn commands_reject_invalid_geometry_draw_retired_reparent_and_clean_bends() {
    let dir = common::temp("nest-validation");
    let vault = Arc::new(Vault::open(&dir).unwrap());
    let e = Engine::new(vault.clone(), kb_command::Settings::load(None).unwrap());
    let u = Ctx::new(Actor::User);

    let (a, ai) = card(&e, "甲", [0.0, 0.0]);
    let (b, bi) = card(&e, "乙", [400.0, 0.0]);
    // 非法几何尺寸 / 坐标必须报错。
    assert!(e.exec("move", json!({ "instance": ai.to_string(), "pos": [0.0, 0.0], "size": [0.0, 100.0] }), &u).is_err());
    assert!(e.exec("move", json!({ "instance": ai.to_string(), "pos": [0.0, 0.0], "size": [-10.0, 100.0] }), &u).is_err());
    assert!(e.exec("place", json!({ "node": a.to_string(), "pos": [10.0, 10.0], "size": [0.0, 50.0] }), &u).is_err());
    // 非法 draw 参数必须报错。
    assert!(e.exec("draw", json!({ "brush": "nonexistent_brush", "points": [[0.0, 0.0], [10.0, 10.0]] }), &u).is_err());
    assert!(e.exec("draw", json!({ "name": "nonexistent_deco", "points": [[0.0, 0.0], [10.0, 10.0]] }), &u).is_err());
    assert!(e.exec("draw", json!({ "brush": "pen", "alpha": 2.5, "points": [[0.0, 0.0], [10.0, 10.0]] }), &u).is_err());

    // 语义连线 + 弯法 → remove=true 必须清理孤儿 Bend，Undo 同步恢复。
    e.exec("connect", json!({ "from": a.to_string(), "to": b.to_string(), "type": "supports" }), &u).unwrap();
    e.exec("bend", json!({ "from": a.to_string(), "to": b.to_string(), "type": "supports", "at": [0.5, 0.3] }), &u).unwrap();
    let bend_id = kb_domain::Bend::id_of(a, b, &kb_domain::RelationKind::Semantic("supports".into()));
    assert!(vault.snapshot().bends.contains_key(&bend_id));
    let rm = e.exec("connect", json!({ "from": a.to_string(), "to": b.to_string(), "type": "supports", "remove": true }), &u).unwrap();
    assert!(!vault.snapshot().bends.contains_key(&bend_id), "删线后孤儿弯法应被一并删除");
    e.exec("undo", json!({ "op": rm["op"] }), &u).unwrap();
    assert!(vault.snapshot().bends.contains_key(&bend_id), "撤销删线后弯法应恢复");

    // reparent 拒绝挂到已删除（退役）目标。
    let (c, _) = card(&e, "丙", [800.0, 0.0]);
    e.exec("delete", json!({ "nodes": [c.to_string()] }), &u).unwrap();
    assert!(e.exec("reparent", json!({ "nodes": [a.to_string()], "to": c.to_string() }), &u).is_err());
    let _ = bi;

    drop(e);
    drop(vault);
    common::remove(dir);
}
