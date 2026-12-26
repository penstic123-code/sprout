//! 命令线程的测试：撤销分组、建卡、拖动落点、AI 一轮的撤回。

use std::sync::Arc;

use kb_command::{Ctx, Engine};
use kb_domain::{Actor, Id, Instance, RelationKind, Snapshot, Store};
use serde_json::{json, Value};

fn id(v: &Value, k: &str) -> Id {
    v[k].as_str().unwrap().parse().unwrap()
}

/// 一批跨页放置只有一个 op。回执在中间又有新编辑时仍然能精确撤销，重复放置不能复制卡。
#[test]
fn delivery_receipts_follow_the_operation_not_the_latest_edit() {
    use super::{Destination, Reply, Request};
    use kb_domain::{board, deck, prop};
    use crate::float_window::Peek;
    let dir = std::env::temp_dir().join(format!("kb-app-test-delivery-{}-{}", std::process::id(), super::next_tag()));
    let vault = Arc::new(kb_store::Vault::open(&dir).unwrap());
    let e = Arc::new(Engine::new(vault.clone(), kb_command::Settings::load(None).unwrap()));
    let mut w = worker(&e, &dir);
    let create = |title| id(&e.exec("create", json!({ "title": title }), &Ctx::new(Actor::User)).unwrap(), "id");
    let (a, b) = (create("先读原文"), create("下周继续"));
    let send = |w: &mut super::Worker, nodes, to| w.step(None, Request::Deliver { nodes, to }).reply;
    let Reply::Saved(first) = send(&mut w, vec![a, a], Destination::Flash) else { panic!("制卡应成功") };
    let op = first.op.unwrap();
    assert!(matches!(first.view, Some(Peek::Card(id)) if id == a));
    assert_eq!(w.history.undo.len(), 1);
    assert!(matches!(send(&mut w, vec![a], Destination::Flash), Reply::Saved(r) if r.op.is_none() && r.text == "已是闪卡"));
    assert_eq!(w.history.undo.len(), 1);
    let mark = |on| Request::act("flashcard", json!({ "nodes": [a], "on": on }));
    assert!(matches!(w.step(None, mark(true)).reply, Reply::Saved(r) if r.text == "已是闪卡" && r.op.is_none()));
    let Reply::Saved(removed) = w.step(None, mark(false)).reply else { panic!("取消闪卡") };
    assert_eq!(removed.text, "已取消闪卡");
    assert_ne!(deck::mark(&vault.snapshot(), &vault.snapshot().nodes[&a]), Some(deck::Mark::Card));
    w.handle(Request::UndoSaved(removed.op.unwrap()));
    assert_eq!(deck::mark(&vault.snapshot(), &vault.snapshot().nodes[&a]), Some(deck::Mark::Card));
    assert!(matches!(w.step(None, Request::act("gather", json!({ "ids": [Id(0)] }))).reply, Reply::Failed(_)));
    let Reply::Saved(second) = send(&mut w, vec![b], Destination::Plan) else { panic!("快速安排") };
    assert!(second.op.is_some());
    assert!(matches!(w.step(None, Request::UndoSaved(op.clone())).reply, Reply::Saved(r) if r.text == "已撤销"));
    let s = vault.snapshot();
    assert_eq!(deck::mark(&s, &s.nodes[&a]), None);
    assert!(prop::of(&s, b, "importance").is_some(), "后面的日程不能被误撤");
    assert!(matches!(w.step(None, Request::UndoSaved(op)).reply, Reply::Said(_)));
    assert!(matches!(send(&mut w, vec![b], Destination::Plan), Reply::Saved(r) if r.op.is_none()));
    w.handle(Request::act("set_property", json!({"node":a,"key":"due","value":"2027-01-18T08:00"})));
    assert!(matches!(send(&mut w, vec![a], Destination::Plan), Reply::Saved(r) if r.op.is_none()));
    assert_eq!(prop::of(&vault.snapshot(), a, "due"), Some(prop::Value::Date("2027-01-18T08:00".into())));
    assert!(prop::of(&vault.snapshot(), a, "importance").is_none());
    let Reply::Saved(both) = send(&mut w, vec![a, b, b], Destination::Board) else { panic!("放到白板应成功") };
    let s = vault.snapshot();
    let placed = |node| board::placed(&s, node).next().unwrap();
    assert_ne!(placed(a).pos, placed(b).pos, "卡片不能互相盖住");
    assert!(both.op.is_some() && both.view.is_none() && both.text.contains("2 张"));
    assert!(matches!(send(&mut w, vec![a], Destination::Board), Reply::Saved(r) if r.op.is_none() && matches!(r.view, Some(Peek::Board(id)) if id == a)));
    assert_eq!(board::placed(&vault.snapshot(), a).count(), 1);
    let Reply::Saved(off) = w.step(None, Request::Unplace(vec![placed(a).id])).reply else { panic!("收回") };
    assert_eq!(off.text, "已移到收集盒");
    assert!(board::placed(&vault.snapshot(), a).next().is_none());
    w.handle(Request::UndoSaved(off.op.unwrap()));
    assert_eq!(board::placed(&vault.snapshot(), a).next().unwrap().pos, placed(a).pos);
    w.handle(Request::UndoSaved(both.op.unwrap()));
    assert!(board::placed(&vault.snapshot(), b).next().is_none());
    let raw = json!({"to":"inbox", "session":"s-1", "flashcard":true, "turns":[{"title":"测试问题", "answer":"测试回答"}]});
    let Reply::Saved(saved) = w.step(None, Request::Keep(raw)).reply else { panic!("AI 回答转闪卡") };
    let Some(Peek::Card(kept)) = saved.view else { panic!("应原地可查看") };
    let s = vault.snapshot();
    assert_eq!(s.nodes[&kept].title, "测试问题");
    assert_eq!(s.nodes[&kept].body, "测试回答");
    assert_eq!(deck::mark(&s, &s.nodes[&kept]), Some(deck::Mark::Card));
    assert!(prop::of(&s, kept, "chat_session").is_some());
    w.handle(Request::UndoSaved(saved.op.unwrap()));
    assert!(!vault.snapshot().nodes.contains_key(&kept));
    let raw = json!({"to":"here", "pos":[21., -34.], "turns":[{"answer":"精确落点"}]});
    let Reply::Saved(saved) = w.step(None, Request::Keep(raw)).reply else { panic!("AI 回答放到白板") };
    let Some(Peek::Card(kept)) = saved.view else { panic!("单张卡可查看") };
    assert_eq!(board::placed(&vault.snapshot(), kept).next().unwrap().pos, [21., -34.]);
    let before = w.history.undo.clone();
    assert!(matches!(w.step(None, Request::Keep(json!({"to":"inbox","turns":[]}))).reply, Reply::Failed(_)));
    assert!(matches!(send(&mut w, vec![a, Id(0)], Destination::Flash), Reply::Failed(_)));
    let commands = super::steps::reparent(&[a], Id(0));
    assert!(matches!(send(&mut w, vec![a], Destination::At { commands, message:"已放好" }), Reply::Failed(_)));
    assert_eq!(w.history.undo, before);
    drop((w,e,vault));
    std::fs::remove_dir_all(&dir).ok();
}

/// 同一块里接连打字的几次写回是一次撤销；中间夹了别的动作、换了块（join = false）就另起一组。
#[test]
fn typing_in_one_block_is_one_undo() {
    let mut h = super::history::History::default();
    h.typed("a".into(), false);
    h.typed("b".into(), true);
    h.typed("c".into(), true);
    assert_eq!(h.undo, vec![vec!["a", "b", "c"]]);
    h.typed("d".into(), false);
    h.record(vec!["move".into()]);
    h.typed("e".into(), true);
    assert_eq!(h.undo.len(), 4, "换块、别的动作之后不再并");
}

/// 目录视图搬一批卡到子白板（board_steps.rs `gather_steps`）：都落到目标上、互不压着，一次撤销全回原处。
#[test]
fn gathering_cards_onto_a_board_is_one_undo() {
    let dir = std::env::temp_dir().join(format!("kb-app-test-gather-{}", std::process::id()));
    if dir.exists() {
        std::fs::remove_dir_all(&dir).unwrap();
    }
    let vault = Arc::new(kb_store::Vault::open(&dir).unwrap());
    let settings = kb_command::Settings::load(None).unwrap();
    let e = Engine::new(vault.clone(), settings.clone());
    let u = Ctx::new(Actor::User);
    let card = |pos: [f64; 2]| {
        let out = e.exec("new_card", json!({ "pos": pos }), &u).unwrap();
        id(&out["results"][1], "instance")
    };
    let cards = [card([0.0, 0.0]), card([600.0, 0.0])];
    let out = e.exec("new_frame", json!({ "at": [0.0, 900.0] }), &u).unwrap();
    let frame = id(&out["results"][1], "instance");
    let before = vault.snapshot().instances.clone();
    let to = kb_domain::board::Space::Frame { region: inst(&vault.snapshot(), frame).region, frame };
    // 一张还没上板的卡（"导入的资料"里勾的）：摆上去，和挪过来的互不压着。
    let loose = id(&e.exec("create", json!({ "title": "还没上板" }), &u).unwrap(), "id");
    let ids: Vec<Id> = cards.into_iter().chain([frame]).collect();
    let out = e.exec("gather", json!({ "ids": ids, "bring": [loose], "region": to.region(), "parent": to.parent() }), &u).unwrap();
    assert_eq!(out["results"].as_array().unwrap().len(), 3, "目标框自己不挪");
    let moved = vault.snapshot();
    assert!(cards.iter().all(|c| inst(&moved, *c).parent == Some(frame)));
    assert_ne!(inst(&moved, cards[0]).pos, inst(&moved, cards[1]).pos);
    let placed = moved.instances.iter().find(|i| i.node == loose).expect("摆上去了");
    assert!(placed.parent == Some(frame) && cards.iter().all(|c| inst(&moved, *c).pos != placed.pos));
    e.exec("undo", json!({ "ops": [out["op"]] }), &u).unwrap();
    assert_eq!(vault.snapshot().instances, before);
}

/// 新建的卡没写就删（Discard）：卡没了，撤销栈里"建"那一项也拿掉（不留一项撤了看不见变化的）；
/// 建完又做过别的动作时，删除照常记一项，撤销能把卡找回来。空标题命令层收。
#[test]
fn discarded_new_card_leaves_no_undo() {
    let dir = std::env::temp_dir().join(format!("kb-app-test-discard-{}", std::process::id()));
    if dir.exists() {
        std::fs::remove_dir_all(&dir).unwrap();
    }
    let vault = Arc::new(kb_store::Vault::open(&dir).unwrap());
    let settings = kb_command::Settings::load(None).unwrap();
    let e = Engine::new(vault.clone(), settings);
    let u = Ctx::new(Actor::User);
    let mut h = super::history::History::default();
    let make = |h: &mut super::history::History| {
        let out = e.exec("new_card", json!({ "pos": [0.0, 0.0] }), &u).unwrap();
        h.record(vec![out["op"].as_str().unwrap().to_string()]);
        id(&out["results"][1], "instance")
    };
    let discard = |h: &mut super::history::History, i: Id| {
        let node = inst(&vault.snapshot(), i).node;
        let op = e.exec("discard_empty", json!({ "node": node }), &u).unwrap()["op"].as_str().unwrap().to_string();
        h.fold(op, |c| super::history::creates(e.store(), c, node));
    };
    let a = make(&mut h);
    assert_eq!(vault.snapshot().nodes[&inst(&vault.snapshot(), a).node].title, "", "新卡标题是空的");
    discard(&mut h, a);
    assert!(vault.snapshot().instances.is_empty(), "空卡删掉了");
    assert!(h.undo.is_empty(), "建了又删不留撤销项");
    let b = make(&mut h);
    h.record(vec!["别的动作".into()]);
    discard(&mut h, b);
    assert_eq!(h.undo.len(), 3, "中间夹了别的动作：删除另记一项");
    // "＋"建的空白纸（不摆上白板的草稿）：同一条规则，写了字就不算空。
    let out = e.exec("create", json!({}), &u).unwrap();
    let (draft, op) = (id(&out, "id"), out["op"].as_str().unwrap().to_string());
    h.record(vec![op]);
    let gone = e.exec("discard_empty", json!({ "node": draft }), &u).unwrap()["op"].as_str().unwrap().to_string();
    h.fold(gone, |c| super::history::creates(e.store(), c, draft));
    assert!(!vault.snapshot().nodes.contains_key(&draft) && h.undo.len() == 3, "空白纸删掉了、不留撤销项");
    // 清标题：用户写空串清掉，AI 写空串不改。
    let n = id(&e.exec("create", json!({ "title": "有名字" }), &u).unwrap(), "id");
    assert!(e.exec("patch", json!({ "node": n, "title": "" }), &Ctx::new(Actor::Ai)).is_err() && vault.snapshot().nodes[&n].title == "有名字", "AI 的空串不改");
    e.exec("patch", json!({ "node": n, "title": "" }), &u).unwrap();
    assert_eq!(vault.snapshot().nodes[&n].title, "", "用户清掉标题");
    std::fs::remove_dir_all(&dir).ok();
}

fn inst(s: &Snapshot, i: Id) -> Instance {
    s.instances.iter().find(|x| x.id == i).unwrap().clone()
}

/// 拖进框：松手后父级是那个框、位置是落点在框里的局部坐标，包含关系跟着加上；撤销一次全回去。
#[test]
fn drop_into_frame_then_undo() {
    let dir = std::env::temp_dir().join(format!("kb-app-test-drop-{}", std::process::id()));
    if dir.exists() {
        std::fs::remove_dir_all(&dir).unwrap();
    }
    let vault = Arc::new(kb_store::Vault::open(&dir).unwrap());
    let settings = kb_command::Settings::load(None).unwrap();
    let geometry = settings.space.geometry();
    let e = Engine::new(vault.clone(), settings);
    let u = Ctx::new(Actor::User);
    let card = |title: &str, at: [f64; 2]| {
        let n = id(&e.exec("create", json!({ "title": title, "body": title, "status": "confirmed" }), &u).unwrap(), "id");
        (n, id(&e.exec("place", json!({ "node": n.to_string(), "pos": at }), &u).unwrap(), "instance"))
    };
    // 一个框（枢纽卡 + 一个子项）和根空间里一张散卡。
    let (g, gi) = card("框", [0.0, 0.0]);
    let (c, _) = card("子项", [0.0, 400.0]);
    e.exec("connect", json!({ "from": g.to_string(), "to": c.to_string(), "type": "child" }), &u).unwrap();
    let (x, xi) = card("散卡", [900.0, 0.0]);
    let before = vault.snapshot();
    let (frame, loose) = (inst(&before, gi), inst(&before, xi));

    // 从外面拖进框：落在松手处的世界坐标，不被弹飞到另一头，原框内子项世界位置不动。
    let at = [frame.pos[0] + 50.0, frame.pos[1]];
    let delta = [at[0] - loose.pos[0], at[1] - loose.pos[1]];
    let moves = crate::board_steps::drop_moves(&before, geometry, &[xi], delta, None, Some(gi));
    let out = e.exec("batch", json!({ "commands": moves }), &u).unwrap();
    let s = vault.snapshot();
    let moved = inst(&s, xi);
    assert_eq!(moved.parent, Some(gi), "拖进了框");
    let landed = kb_layout::space::Spaces::of(&s, geometry).convert(Some(gi), None, moved.pos);
    assert!((landed[0] - at[0]).abs() < 1e-6 && (landed[1] - at[1]).abs() < 1e-6, "世界坐标 {:?}，应落在松手处 {at:?}", landed);
    assert!(s.relations.iter().any(|r| r.from == g && r.to == x && r.kind == RelationKind::Contains), "框包含它");

    e.exec("undo", json!({ "ops": [out["op"]] }), &u).unwrap();
    let s = vault.snapshot();
    assert_eq!(format!("{:?}", inst(&s, xi)), format!("{loose:?}"), "撤销后回到根空间原位");
    assert_eq!(s.relations.len(), before.relations.len());
    drop(e);
    drop(vault);
    std::fs::remove_dir_all(&dir).unwrap();
}
/// 框和框里的卡一起选中拖动：只拖框，卡仍在框里、局部坐标不变；框挪到了落点。
#[test]
fn drag_frame_with_its_child_keeps_child_inside() {
    let dir = std::env::temp_dir().join(format!("kb-app-test-lift-{}", std::process::id()));
    if dir.exists() {
        std::fs::remove_dir_all(&dir).unwrap();
    }
    let vault = Arc::new(kb_store::Vault::open(&dir).unwrap());
    let settings = kb_command::Settings::load(None).unwrap();
    let geometry = settings.space.geometry();
    let e = Engine::new(vault.clone(), settings);
    let u = Ctx::new(Actor::User);
    let card = |title: &str, at: [f64; 2]| {
        let n = id(&e.exec("create", json!({ "title": title, "body": title, "status": "confirmed" }), &u).unwrap(), "id");
        (n, id(&e.exec("place", json!({ "node": n.to_string(), "pos": at }), &u).unwrap(), "instance"))
    };
    let (g, gi) = card("框", [0.0, 0.0]);
    let (c, ci) = card("子项", [0.0, 400.0]);
    e.exec("connect", json!({ "from": g.to_string(), "to": c.to_string(), "type": "child" }), &u).unwrap();
    let before = vault.snapshot();
    let (frame, child) = (inst(&before, gi), inst(&before, ci));
    assert_eq!(child.parent, Some(gi));

    let picked: std::collections::HashSet<Id> = [gi, ci].into();
    let ids: Vec<Id> = kb_layout::space::lifted(&before, &picked).into_iter().collect();
    assert_eq!(ids, vec![gi], "只拖框");
    let moves = crate::board_steps::drop_moves(&before, geometry, &ids, [500.0, 0.0], None, None);
    e.exec("batch", json!({ "commands": moves }), &u).unwrap();
    let s = vault.snapshot();
    assert_eq!(inst(&s, ci).parent, Some(gi), "卡仍在框里");
    assert_eq!(inst(&s, ci).pos, child.pos, "框里的局部坐标不变");
    assert_eq!(inst(&s, gi).pos, [frame.pos[0] + 500.0, frame.pos[1]], "框挪到了落点");
    drop(e);
    drop(vault);
    std::fs::remove_dir_all(&dir).unwrap();
}

/// 拖起一张卡就放到最上面：z 和位置同一步写，一次撤销一起回去（design/map.md R5）。
#[test]
fn drag_puts_card_on_top_in_one_undo() {
    let dir = std::env::temp_dir().join(format!("kb-app-test-drag-top-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    let vault = Arc::new(kb_store::Vault::open(&dir).unwrap());
    let settings = kb_command::Settings::load(None).unwrap();
    let geometry = settings.space.geometry();
    let e = Engine::new(vault.clone(), settings);
    let u = Ctx::new(Actor::User);
    let card = |title: &str, at: [f64; 2]| {
        let n = id(&e.exec("create", json!({ "title": title, "body": title, "status": "confirmed" }), &u).unwrap(), "id");
        id(&e.exec("place", json!({ "node": n.to_string(), "pos": at }), &u).unwrap(), "instance")
    };
    let (under, _over) = (card("下", [0.0, 0.0]), card("上", [40.0, 0.0]));
    let before = vault.snapshot();
    let moves = crate::board_steps::drop_moves(&before, geometry, &[under], [10.0, 0.0], None, None);
    let done = e.exec("batch", json!({ "commands": moves }), &u).unwrap();
    let after = vault.snapshot();
    assert_eq!(inst(&after, under).z, Some(1.0), "松手后盖在另一张上面");
    e.exec("undo", json!({ "ops": [done["op"].as_str().unwrap()] }), &u).unwrap();
    let back = inst(&vault.snapshot(), under);
    assert_eq!((back.z, back.pos), (None, inst(&before, under).pos), "一次撤销，位置和层次一起回去");
    drop(e);
    drop(vault);
    std::fs::remove_dir_all(&dir).unwrap();
}

/// 框里拖一张卡：落在松手的地方，框里别的卡在白板上一点不动（框的中心跟着子项变，nest.rs 第 5 条补回去）。
#[test]
fn drag_inside_frame_lands_and_siblings_stay() {
    let dir = std::env::temp_dir().join(format!("kb-app-test-inside-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    let vault = Arc::new(kb_store::Vault::open(&dir).unwrap());
    let settings = kb_command::Settings::load(None).unwrap();
    let geometry = settings.space.geometry();
    let e = Engine::new(vault.clone(), settings);
    let u = Ctx::new(Actor::User);
    let card = |title: &str, at: [f64; 2]| {
        let n = id(&e.exec("create", json!({ "title": title, "body": title, "status": "confirmed" }), &u).unwrap(), "id");
        (n, id(&e.exec("place", json!({ "node": n.to_string(), "pos": at }), &u).unwrap(), "instance"))
    };
    let (g, gi) = card("框", [0.0, 0.0]);
    let kids: Vec<(Id, Id)> = (0..2).map(|k| card(&format!("子{k}"), [k as f64 * 400.0, 2000.0])).collect();
    for (c, _) in &kids {
        e.exec("connect", json!({ "from": g.to_string(), "to": c.to_string(), "type": "child" }), &u).unwrap();
    }
    let before = vault.snapshot();
    let world = |s: &Snapshot, i: Id| kb_layout::space::Spaces::of(s, geometry).convert(Some(gi), None, inst(s, i).pos);
    let (a, b) = (kids[0].1, kids[1].1);
    let (a0, b0) = (world(&before, a), world(&before, b));
    let moves = crate::board_steps::drop_moves(&before, geometry, &[b], [700.0, 300.0], None, Some(gi));
    e.exec("batch", json!({ "commands": moves }), &u).unwrap();
    let s = vault.snapshot();
    let (a1, b1) = (world(&s, a), world(&s, b));
    assert!((a1[0] - a0[0]).abs() < 1e-6 && (a1[1] - a0[1]).abs() < 1e-6, "没拖的卡不动：{a0:?} → {a1:?}");
    assert!((b1[0] - b0[0] - 700.0).abs() < 1e-6 && (b1[1] - b0[1] - 300.0).abs() < 1e-6, "拖的卡落在松手处：{b0:?} → {b1:?}");
    drop(e);
    drop(vault);
    std::fs::remove_dir_all(&dir).ok();
}

/// 新建（双击空白、便签、文字）在演示库上真的建得出来：普通卡不带 kind 也过命令层；落进框的放进那个框。
#[test]
fn create_card_sticky_and_into_frame() {
    let dir = std::env::temp_dir().join(format!("kb-app-test-create-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    let vault = Arc::new(kb_store::Vault::open(&dir).unwrap());
    let settings = kb_command::Settings::load(None).unwrap();
    let e = Engine::new(vault.clone(), settings);
    crate::demo::seed(&e);
    let u = Ctx::new(Actor::User);
    let s = vault.snapshot();
    let frame = s.instances.iter().find(|i| s.instances.iter().any(|c| c.parent == Some(i.id))).map(|i| i.id).unwrap();
    let sticky = Some("face = \"sticky\"".to_string());
    for (kind, into, style) in [(None, None, None), (Some("text"), None, None), (None, None, sticky), (None, Some(frame), None)] {
        let out = e.exec("new_card", json!({ "pos": [100.0, 100.0], "into": into, "kind": kind, "style": style }), &u).unwrap_or_else(|err| panic!("{kind:?} {into:?}：{err}"));
        let made = id(&out["results"][1], "instance");
        assert_eq!(inst(&vault.snapshot(), made).parent, into, "放进了落点下的框");
    }
    drop(e);
    drop(vault);
    std::fs::remove_dir_all(&dir).unwrap();
}

/// 独立地图里建卡（主人报"自带的另一张地图里卡都不见了、新建的卡立马消失"）：教程库自带的地图和「＋ 新地图」建的空地图，
/// 在地图根上 new_card（here = into = 地图框，和界面 `land` 发的一样）：新卡在落点、原有的卡不动，镜头开着这张地图时画得出、点得中。
/// 以前地图根框跟普通框一样"长大后把里面整体平移回中心"，镜头正是用这些坐标看的，于是整张地图在镜头下跳走；
/// 新卡跟着跳出画面，编辑框找不到位置、自己收口，空卡随即被删——就是"立马消失"。
#[test]
fn card_made_on_a_map_is_drawn_there() {
    let dir = std::env::temp_dir().join(format!("kb-app-test-map-card-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    let vault = Arc::new(kb_store::Vault::open(&dir).unwrap());
    let settings = kb_command::Settings::load(None).unwrap();
    let e = Engine::new(vault.clone(), settings.clone());
    kb_tutorial::run(&e).unwrap();
    let u = Ctx::new(Actor::User);
    let theme = kb_theme::load(&[]).unwrap();
    let empty = std::collections::HashSet::new();
    let ui = kb_scene::Ui { selected: &empty, ..kb_scene::Ui::default() };
    // 镜头开着地图 map、对准它空间里的点 at，屏幕正中点得中的那张。
    let top_at = |s: &Arc<Snapshot>, map: Id, at: [f64; 2]| {
        let mut board = kb_scene::Board::new(kb_scene::space::Config { geometry: settings.space.geometry(), lines: 3 });
        let view = kb_scene::Viewport { pan: [500.0 - at[0], 400.0 - at[1]], zoom: 1.0, dpr: 1.0, size: [1000.0, 800.0] };
        let _ = board.frame(s, &view, Some(map), &theme, &ui, 1.0);
        let _ = board.frame(s, &view, Some(map), &theme, &ui, 2.0);
        board.index().top([500.0, 400.0])
    };
    // 自带的「另一张地图」（教程库经命令 map 移出）和位置栏「＋ 新地图」建的空地图，两条路一样。
    let s = vault.snapshot();
    let tutorial = s.instances.iter().find(|i| kb_domain::board::is_map(&s, i)).map(|i| i.id).expect("教程库有一张单独的地图");
    let old = s.instances.iter().find(|i| i.parent == Some(tutorial)).cloned().expect("地图里有卡");
    assert_eq!(top_at(&s, tutorial, old.pos), Some(old.id), "自带地图里原有的卡画得出来");
    let fresh = id(&e.exec("map", json!({ "new": true }), &u).unwrap(), "frame");
    // 落点离原有内容远（框要长大）：地图的坐标就是镜头的坐标，谁都不许跟着挪。
    for (map, at) in [(tutorial, [old.pos[0] + 3000.0, old.pos[1] + 2000.0]), (fresh, [2500.0, -1800.0])] {
        let out = e.exec("new_card", json!({ "pos": at, "here": map, "into": map }), &u).unwrap();
        let card = id(&out["results"][1], "instance");
        let s = vault.snapshot();
        assert_eq!(inst(&s, card).parent, Some(map), "卡落在地图框里");
        assert_eq!(kb_domain::board::map_of(&s, &inst(&s, card)), Some(map), "卡属于这张地图");
        assert_eq!(inst(&s, card).pos, at, "新卡就在落点，没被挪走");
        assert_eq!(top_at(&s, map, at), Some(card), "开着这张地图时新卡画在落点上");
    }
    assert_eq!(inst(&vault.snapshot(), old.id).pos, old.pos, "地图里原有的卡没跟着挪");
    drop(e);
    drop(vault);
    let _ = std::fs::remove_dir_all(&dir);
}

/// 一轮 AI 是一次撤销（design/ai-demo.md「撤销」）：假模型一轮里开演示板摆一张用户的卡（demo_step）、挪那张卡、删另一张用户的卡；
/// 这一轮结束发的 `Action` 经 `Request::Record` 进命令线程的撤销历史，回「AI 改了 2 张」（板里的不算）；一次 Undo 整轮回去，删掉的也回来。
/// 重做以后又做了别的动作，「撤回」（`Revert`）照样整轮撤掉，撤回本身记成一次撤销。
#[test]
fn ai_turn_is_one_undo_and_revert() {
    use std::sync::atomic::AtomicBool;
    use kb_ai::{providers::{call, text, Fake}, Chat, SessionEvent};
    let dir = std::env::temp_dir().join(format!("kb-app-test-aiturn-{}", std::process::id()));
    if dir.exists() {
        std::fs::remove_dir_all(&dir).unwrap();
    }
    let vault = Arc::new(kb_store::Vault::open(&dir).unwrap());
    let e = Arc::new(Engine::new(vault.clone(), kb_command::Settings::load(None).unwrap()));
    let u = Ctx::new(Actor::User);
    let place = |t: &str, x: f64| {
        let n = id(&e.exec("create", json!({ "title": t }), &u).unwrap(), "id");
        (n, id(&e.exec("place", json!({ "node": n, "region": "main", "pos": [x, 0.0] }), &u).unwrap(), "instance"))
    };
    let ((a, ai), (b, _)) = (place("甲", 0.0), place("乙", 400.0));
    let script = vec![
        vec![
            text("讲一下。"),
            call("s", "demo_step", json!({ "title": "第一步", "cards": [a] })),
            call("m", "move", json!({ "instance": ai, "pos": [120.0, 60.0] })),
            call("d", "delete", json!({ "nodes": [b] })),
        ],
        vec![text("好了。")],
    ];
    let settings = kb_ai::Settings::load(Some(&dir)).unwrap();
    let chat = Chat::new(e.clone(), Arc::new(Fake::new(script)), Arc::new(Fake::new(vec![])), &settings).unwrap();
    let session = chat.new_session("测试").unwrap();
    let mut record = None;
    chat.run(session, "讲讲", &AtomicBool::new(false), &mut |ev| {
        // 同 chat/mod.rs `poll`：这一轮的 Action 原样变成 Record。
        if let SessionEvent::Action(ops) = ev {
            record = Some(super::Request::Record(ops));
        }
    });
    let state = |s: &Snapshot| (s.nodes.contains_key(&b), inst(s, ai).pos, s.nodes.values().any(kb_domain::demo::is_demo));
    assert_eq!(state(&vault.snapshot()), (false, [120.0, 60.0], true), "这一轮的三件事都做了");
    let mut w = worker(&e, &dir);
    match w.handle(record.expect("这一轮改了白板，发了 Action")) {
        super::Reply::AiChanged(Some(c)) => assert_eq!((c.n, c.boards), (2, vec![None]), "挪的甲、删的乙，都在根空间；演示板和板里的实例不算"),
        _ => panic!("碰了用户的卡要回 AiChanged"),
    }
    assert_eq!(w.history.undo.len(), 1, "整轮一组");
    let rev = vault.snapshot().rev;
    w.handle(super::Request::Undo);
    assert_eq!(state(&vault.snapshot()), (true, [0.0, 0.0], false), "一次撤销整轮回去：乙回来、甲回原位、演示板没了");
    assert_eq!(vault.snapshot().rev, rev + 1, "整轮撤销在操作日志里只是一个操作");
    // 重做后又做了别的（建一张草稿），撤回照样整轮撤掉，草稿留着。
    w.handle(super::Request::Redo);
    let redone = w.history.undo.last().cloned().unwrap();
    assert_eq!(state(&vault.snapshot()), (false, [120.0, 60.0], true), "重做整轮");
    w.handle(super::Request::act("create", json!({})));
    w.handle(super::Request::Revert(redone));
    assert_eq!(state(&vault.snapshot()), (true, [0.0, 0.0], false), "撤回整轮，删掉的回来");
    assert_eq!((w.history.undo.len(), w.history.redo.len()), (1, 1), "撤销栈只剩草稿；撤回的整轮进重做栈，还能做回来");
    drop((w, chat));
    std::fs::remove_dir_all(&dir).ok();
}

#[test]
fn picture_edits_are_undoable_and_preserve_attachments() {
    use super::{PictureEdit as E, Request};
    let dir=std::env::temp_dir().join(format!("kb-pic-{}-{}",std::process::id(),super::next_tag()));
    let vault=Arc::new(kb_store::Vault::open(&dir).unwrap());
    let engine=Arc::new(Engine::new(vault.clone(),kb_command::Settings::load(None).unwrap()));
    let mut w=worker(&engine,&dir);
    let source=dir.join("orig.png");
    image::RgbaImage::new(64,32).save(&source).unwrap();
    let file=vault.import_file(kb_domain::Import::Path(&source)).unwrap();
    let original=dir.join("files").join(&file);
    let line=kb_domain::media::line(&file,"说明");
    let initial=format!("前文\n\n{line}\n\n后文");
    let node=id(&engine.exec("create",json!({"title":"图","body":initial}),&Ctx::new(Actor::User)).unwrap(),"id");
    let body=||vault.snapshot().nodes[&node].body.clone();
    let idx=kb_domain::markdown::parse(&initial).iter().position(|b|matches!(b.kind,kb_domain::markdown::Kind::Image{..})).unwrap();
    let replace=dir.join("替换.png");
    image::RgbaImage::new(100,48).save(&replace).unwrap();
    for (op,dim) in [(E::Width(0.5),None),(E::Move(0),None),(E::Crop([0.,0.,0.5,1.]),Some((32,32))),(E::Replace(replace),Some((100,48))),(E::Delete,None)] {
        let old=body();
        w.handle(Request::Picture{node,block:idx,body:old.clone(),edit:op});
        assert_ne!(body(),old);
        assert!(body().contains("前文")&&body().contains("后文"));
        if let Some(dim)=dim {
            let src=kb_domain::media::first(&body()).unwrap().0;
            assert_eq!(image::image_dimensions(dir.join(src)).unwrap(),dim);
            assert_eq!(image::image_dimensions(&original).unwrap(),(64,32));
        }
        w.handle(Request::Undo);
        assert_eq!(body(),old);
    }
    w.handle(Request::Picture{node,block:idx,body:"过期".into(),edit:E::Delete});
    assert_eq!(body(),initial);
    drop((w,engine,vault));
    std::fs::remove_dir_all(dir).ok();
}

/// 测试用的命令线程工人：排回队列的请求没人收。
fn worker(e: &Arc<Engine>, dir: &std::path::Path) -> super::Worker {
    let back = super::Back(std::sync::mpsc::channel().0);
    let brain = crate::ai::Ai::new(e.clone(), dir.to_path_buf(), Arc::new(|| {}));
    super::Worker { engine: e.clone(), ai: brain, vault: dir.to_path_buf(), history: super::history::History::default(), timer: crate::organize_timer::Timer::new(), gate: Arc::new(crate::organize_gate::Gate::new(back.clone())), back, jobs: Default::default(), images: Default::default(), view: Default::default(), failed: Default::default() }
}

/// 回音认票号：界面的写入带回自己的票号和它发布的版本；没写成的版本是 None（界面当场撤覆盖，卡回原处）；
/// 命令线程排给自己的请求（这里是管道没开成）没有票号——以前按回复数计数，这类回复让计数下溢，拖动松手的覆盖头一帧就撤了，卡在起点闪一下。
#[test]
fn replies_carry_their_own_ticket() {
    let dir = std::env::temp_dir().join(format!("kb-app-test-ticket-{}", std::process::id()));
    if dir.exists() {
        std::fs::remove_dir_all(&dir).unwrap();
    }
    let vault = Arc::new(kb_store::Vault::open(&dir).unwrap());
    let e = Arc::new(Engine::new(vault.clone(), kb_command::Settings::load(None).unwrap()));
    let mut w = worker(&e, &dir);
    let made = w.step(Some(7), super::Request::act("create", json!({ "title": "甲" })));
    assert_eq!((made.ticket, made.rev), (Some(7), Some(vault.snapshot().rev)), "写成了：带回票号和这一版");
    let missed = w.step(Some(8), super::Request::Resize { inst: Id(1), pos: [0.0, 0.0], size: [1.0, 1.0] });
    assert_eq!((missed.ticket, missed.rev), (Some(8), None), "没写成：没有版本");
    let (tx, rx) = std::sync::mpsc::channel();
    super::Back(tx).send(super::Request::NoPipe).unwrap();
    let (ticket, req) = rx.recv().unwrap();
    assert_eq!(w.step(ticket, req).ticket, None, "自己排回来的请求不带票号");
    drop(w);
    std::fs::remove_dir_all(&dir).ok();
}


/// 临时库走真实的评分、改评、冲突和逐次撤销。回给界面的结果必须和库里的记录一致。
#[test]
fn saved_regrade_and_undo_match_the_vault() {
    use kb_domain::{card, recall::Grade};
    use super::{Request, Reply};
    let dir = std::env::temp_dir().join(format!("kb-review-{}-{}", std::process::id(), super::next_tag()));
    std::fs::create_dir(&dir).unwrap();
    let vault = Arc::new(kb_store::Vault::open(&dir).unwrap());
    let e = Arc::new(Engine::new(vault.clone(), kb_command::Settings::load(None).unwrap()));
    let mut w = worker(&e, &dir);
    let body = "第一问 :: 一\n\n第二问 :: 二";
    let note = id(&e.exec("create", json!({"title":"多卡笔记", "body":body, "props":"flashcard: true"}), &Ctx::new(Actor::User)).unwrap(), "id");
    let tmp = card::cards("多卡笔记", body)[0].key.clone();
    let write = |w: &mut super::Worker, name: &'static str, args: Value| {
        let tag = super::next_tag();
        let applied = w.step(Some(tag), Request::Act(name, args, tag));
        let Reply::Read(key, value, t) = applied.reply else { panic!("no tagged reply") };
        assert_eq!((key, t), (name, tag));
        value
    };
    let first = write(&mut w, "review", json!({"node":note, "card":tmp, "grade":"again"}));
    assert!(first["op"].is_string() && first["card"] != tmp);
    let second = write(&mut w, "review", json!({"node":note, "card":first["card"], "grade":"good", "regrade":true}));
    assert_eq!(vault.last_reviews().unwrap()[0].grade, Grade::Good);
    assert!(write(&mut w, "undo", json!({"ops":[first["op"]]})).is_null(), "改评仍在，不能越过它撤第一次");
    assert_eq!(vault.last_reviews().unwrap()[0].grade, Grade::Good);
    assert_eq!(write(&mut w, "undo", json!({"ops":[second["op"]]}))["ok"], true);
    assert_eq!(vault.last_reviews().unwrap()[0].grade, Grade::Again);
    assert_eq!(write(&mut w, "undo", json!({"ops":[first["op"]]}))["ok"], true);
    assert!(vault.last_reviews().unwrap().is_empty());
    assert_eq!(vault.snapshot().nodes[&note].body, body);
    drop((w, e, vault));
    std::fs::remove_dir_all(&dir).ok();
}

/// 界面请求的 `undo`（收集盒一行的撤销、闪卡改评）和 Ctrl+Z 走同一条路：撤掉的操作出撤销栈、进重做栈，撤销本身不当新动作记，Ctrl+Z 不会卡死。
#[test]
fn act_undo_pops_history() {
    let dir = std::env::temp_dir().join(format!("kb-app-test-actundo-{}", std::process::id()));
    if dir.exists() {
        std::fs::remove_dir_all(&dir).unwrap();
    }
    let vault = Arc::new(kb_store::Vault::open(&dir).unwrap());
    let e = Arc::new(Engine::new(vault.clone(), kb_command::Settings::load(None).unwrap()));
    let mut w = worker(&e, &dir);
    w.handle(super::Request::act("create", json!({ "title": "甲" })));
    let op = w.history.undo.last().unwrap()[0].clone();
    w.handle(super::Request::act("create", json!({ "title": "乙" })));
    let reply = w.handle(super::Request::Act("undo", json!({ "ops": [op] }), 42));
    assert!(matches!(reply, super::Reply::Read("undo", ref v, 42) if v["ok"] == true));
    assert_eq!((w.history.undo.len(), w.history.redo.len()), (1, 1), "撤掉的出撤销栈进重做栈，撤销本身不入栈");
    w.handle(super::Request::Undo);
    assert_eq!((w.history.undo.len(), w.history.redo.len()), (0, 2), "Ctrl+Z 还能继续撤");
    drop(w);
    std::fs::remove_dir_all(&dir).ok();
}

#[test]
fn deciding_suggestions_acknowledges_only_success_and_undoes_as_one_group() {
    use kb_domain::deck::{self, Mark};
    use super::{Reply, Request};
    let dir = std::env::temp_dir().join(format!("kb-app-test-decide-{}-{}", std::process::id(), std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_nanos()));
    let vault = Arc::new(kb_store::Vault::open(&dir).unwrap());
    let e = Arc::new(Engine::new(vault.clone(), kb_command::Settings::load(None).unwrap()));
    let mut w = worker(&e, &dir);
    let propose = |answer: &str| id(&e.exec("propose_card", json!({"question":"同一题", "answer":answer}), &Ctx::new(Actor::Ai)).unwrap(), "id");
    let (a, b) = (propose("甲"), propose("乙"));
    let mark = |node| {
        let snap = vault.snapshot();
        snap.nodes.get(&node).and_then(|n| deck::mark(&snap, n))
    };
    let accept = || Request::DecideCards { nodes: vec![a, b], accept: true };
    assert!(matches!(w.step(None, accept()).reply, Reply::Undoable(ref m) if m == "2 张闪卡已加入复习"));
    assert_eq!((mark(a), mark(b)), (Some(Mark::Card), Some(Mark::Card)));
    assert!(matches!(w.step(None, accept()).reply, Reply::Failed(_)));
    assert_eq!(w.history.undo.len(), 1);
    w.step(None, Request::Undo);
    assert_eq!((mark(a), mark(b)), (Some(Mark::Suggested), Some(Mark::Suggested)));
    assert!(matches!(w.step(None, Request::DecideCards { nodes: vec![b], accept: false }).reply, Reply::Undoable(_)));
    assert_eq!((mark(a), mark(b)), (Some(Mark::Suggested), None));
    w.step(None, Request::Undo);
    assert_eq!(mark(b), Some(Mark::Suggested));
    drop(w);
    drop(e);
    drop(vault);
    let _ = std::fs::remove_dir_all(&dir);
}

/// 隐私：选的本机 CLI 还在检查（或没装）时发话：不造聊天、不建会话、不写库，只说缺了什么；绝不退到密钥那条路或假模型。
/// 选择写在临时库的 settings.toml 里，所以不会碰到真的密钥。
#[test]
fn saying_with_unusable_connection_writes_nothing() {
    use crate::ai::{Ai, SayError};
    let dir = std::env::temp_dir().join(format!("kb-app-test-say-{}", std::process::id()));
    if dir.exists() {
        std::fs::remove_dir_all(&dir).unwrap();
    }
    let vault = Arc::new(kb_store::Vault::open(&dir).unwrap());
    std::fs::write(dir.join("settings.toml"), "[ai]\nchat_backend = \"claude_code\"\n").unwrap();
    let e = Arc::new(Engine::new(vault.clone(), kb_command::Settings::load(None).unwrap()));
    let mut ai = Ai::new(e, dir.clone(), Arc::new(|| {}));
    let say = |ai: &mut Ai| ai.say(None, "你好".into(), Default::default());
    // 后台还没查回来：检查中。
    assert!(matches!(say(&mut ai), Err(SayError::NoModel(m)) if m == "正在检查连接"));
    // 查回来了但没装：说没找到。
    ai.set_logins([kb_ai::State::Missing; kb_ai::Local::COUNT]);
    assert!(matches!(say(&mut ai), Err(SayError::NoModel(m)) if m.contains("没找到")));
    assert!(vault.sessions().unwrap().is_empty() && vault.snapshot().nodes.is_empty(), "没有连接时一个字也不写进库");
}

/// 子白板取色的色板（设置 `[space] tints`，命令层没有主题）和浮条里挑色的色板（主题 `[float_bar] colors`）是同一份。
#[test]
fn board_tints_are_the_float_bar_colours() {
    let theme = kb_theme::load(&[]).unwrap();
    let settings = kb_command::Settings::load(None).unwrap();
    assert_eq!(settings.space.tints, theme.float_bar.colors);
}

/// 卡多高（design/canvas-objects.md「卡多高」）：命令层装上白板的量法后，AI 不给坐标放的卡不压着一张很高的自动高卡；
/// 改字让卡长高时顶边不动（中心往下挪半个差，同一次写入）。
#[test]
fn tall_auto_card_is_measured_by_commands() {
    let dir = std::env::temp_dir().join(format!("kb-app-test-tall-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    let vault = Arc::new(kb_store::Vault::open(&dir).unwrap());
    let e = Engine::new(vault.clone(), kb_command::Settings::load(None).unwrap());
    let sizer = Arc::new(kb_scene::ruler::Sizer::new(None));
    sizer.set_theme(Arc::new(kb_theme::load(&[]).unwrap()));
    e.set_measure(crate::card_measure::of(sizer));
    let (u, ai) = (Ctx::new(Actor::User), Ctx::new(Actor::Ai));
    let lines = |n: usize| (0..n).map(|k| format!("第 {k} 行")).collect::<Vec<_>>().join("\n");
    let tall_node = id(&e.exec("create", json!({ "title": "高", "body": lines(30), "status": "confirmed" }), &u).unwrap(), "id");
    let tall = id(&e.exec("place", json!({ "node": tall_node.to_string(), "pos": [0.0, 0.0] }), &u).unwrap(), "instance");
    let rect = |s: &Snapshot, i: Id| {
        let (p, z) = (inst(s, i).pos, e.geo().spaces(s).size(i));
        [p[0] - z[0] / 2.0, p[1] - z[1] / 2.0, p[0] + z[0] / 2.0, p[1] + z[1] / 2.0]
    };
    let s = vault.snapshot();
    let limit = kb_theme::load(&[]).unwrap().edit.preview_size[1];
    assert_eq!(rect(&s, tall)[3] - rect(&s, tall)[1], limit, "命令层应按预览上限留位");
    assert_eq!(s.nodes[&tall_node].body.trim(), lines(30), "预览省略不截断原文");
    // AI 放一张挨着它的新卡：不给坐标，按量好的尺寸找空处。
    let n = id(&e.exec("create", json!({ "title": "新", "body": "一行", "status": "confirmed" }), &ai).unwrap(), "id");
    let new = id(&e.exec("place", json!({ "node": n.to_string(), "near": tall_node.to_string() }), &ai).unwrap(), "instance");
    let s = vault.snapshot();
    let (a, b) = (rect(&s, tall), rect(&s, new));
    assert!(a[2] <= b[0] || b[2] <= a[0] || a[3] <= b[1] || b[3] <= a[1], "新卡不压高卡：{a:?} {b:?}");
    // 改字长高：顶边不动。
    let top = rect(&s, new)[1];
    e.exec("patch", json!({ "node": n.to_string(), "body": lines(12) }), &u).unwrap();
    let s = vault.snapshot();
    assert!(rect(&s, new)[3] - rect(&s, new)[1] > b[3] - b[1], "长高了");
    assert!((rect(&s, new)[1] - top).abs() < 1e-6, "顶边不动：{top} → {}", rect(&s, new)[1]);
    drop(e);
    drop(vault);
    std::fs::remove_dir_all(&dir).unwrap();
}

/// 长文卡从拖角预览、松手写入、重建命中到撤销，始终使用同一矩形，原文和旁边的卡不变。
#[test]
fn resized_prose_matches_drag_after_save_and_undo() {
    use crate::interact::{Action, Interact, Mods};
    use kb_scene::{Board, Ui, Viewport};
    use std::time::{Duration, Instant};

    let dir = std::env::temp_dir().join(format!("kb-test-resize-{}-{}", std::process::id(), chrono::Utc::now().timestamp_micros()));
    let vault = Arc::new(kb_store::Vault::open(&dir).unwrap());
    let engine = Arc::new(Engine::new(vault.clone(), kb_command::Settings::load(None).unwrap()));
    let theme = Arc::new(kb_theme::load(&[]).unwrap());
    let sizer = Arc::new(kb_scene::ruler::Sizer::new(None));
    sizer.set_theme(theme.clone());
    engine.set_measure(crate::card_measure::of(sizer));
    let mut worker = worker(&engine, &dir);
    let body = "这是从文档复制来的一长段文字，\n其中包含英文和中文 mixed content。\n\n".repeat(30);
    let create = |x| {
        let out = engine.exec("new_card", json!({ "pos": [x, 0.0], "title": format!("笔记 {x}"), "body": body }), &Ctx::new(Actor::User)).unwrap();
        id(&out["results"][1], "instance")
    };
    let (card, other) = (create(0.0), create(640.0));
    let before = vault.snapshot();
    let original = inst(&before, card);
    let geometry = |snap: &Snapshot, i| engine.geo().spaces(snap).size(i);
    assert_eq!(geometry(&before, card), theme.edit.preview_size);
    let mut board = Board::new(crate::vault::default_space());
    let view = Viewport { pan: [600.0, 400.0], zoom: 1.0, dpr: 1.25, size: [1200.0, 800.0] };
    let selected = [card].into();
    let ui = Ui { selected: &selected, ..Ui::default() };
    board.frame(&before, &view, None, &theme, &ui, 0.0);
    let g = crate::canvas::grab(&theme, &before, &board, &view, &selected).unwrap();
    let corner = [f64::from(g.rect[2]), f64::from(g.rect[3])];
    let mut gesture = Interact::new();
    gesture.sel.set([card]);
    let t = Instant::now();
    let press = |gest: &mut Interact, time| gest.press(corner, Mods::default(), &board, &view, time, Some(g), &|_| false, &theme.edit, false);
    // 刚点过一次角又按住拖动，不能误还原成自动尺寸。
    assert!(press(&mut gesture, t).is_none());
    assert!(gesture.release(Mods::default(), &view).is_none());
    assert!(press(&mut gesture, t + Duration::from_millis(100)).is_none());
    gesture.moved(view.to_screen([-32.0, -48.0]), Mods::default(), &board);
    let (_, offset, (_, preview)) = gesture.sizing(&view).unwrap();
    let Some(Action::Resize { id, shift, size, .. }) = gesture.release(Mods::default(), &view) else { panic!("松手应该缩放") };
    assert_eq!((id, size, shift), (card, preview, offset));
    assert!(size[1] < theme.edit.preview_size[1]);
    let pos = [original.pos[0] + shift[0], original.pos[1] + shift[1]];
    worker.handle(super::Request::Resize { inst: card, pos, size });
    let saved = vault.snapshot();
    assert_eq!(geometry(&saved, card), preview);
    assert_eq!(inst(&saved, card).pos, pos);
    assert_eq!(inst(&saved, other), inst(&before, other));
    assert_eq!(saved.nodes[&original.node].body, before.nodes[&original.node].body);
    let mut fresh = Board::new(crate::vault::default_space());
    fresh.frame(&saved, &view, None, &theme, &ui, 1.0);
    let actual = fresh.index().rect(card).unwrap();
    assert_eq!(&actual[..2], &g.rect[..2], "左上角不能跳动");
    assert_eq!([actual[2] - actual[0], actual[3] - actual[1]], size.map(|v| (v * view.scale()) as f32));
    worker.handle(super::Request::Undo);
    assert_eq!(inst(&vault.snapshot(), card), original);
    let click = |gest: &mut Interact, ms| {
        assert!(press(gest, t + Duration::from_millis(ms)).is_none());
        gest.release(Mods::default(), &view)
    };
    assert!(click(&mut gesture, 200).is_none());
    assert!(matches!(click(&mut gesture, 300), Some(Action::AutoSize(i)) if i == card));
    drop((worker, engine, vault));
    std::fs::remove_dir_all(dir).unwrap();
}

/// 全局速记小窗提交（`Request::QuickSave`）：首行当标题、余下当正文，带附件一起导入 `files/` 并可一步摆上目标白板。
#[test]
fn quick_save_attaches_media_and_places_on_target_board() {
    let dir = std::env::temp_dir().join(format!("kb-app-test-quick-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    let vault = Arc::new(kb_store::Vault::open(&dir).unwrap());
    let e = Arc::new(Engine::new(vault.clone(), kb_command::Settings::load(None).unwrap()));
    let sizer = Arc::new(kb_scene::ruler::Sizer::new(None));
    sizer.set_theme(Arc::new(kb_theme::load(&[]).unwrap()));
    e.set_measure(crate::card_measure::of(sizer));

    let shot = dir.join("clip.png");
    let img = image::RgbaImage::from_pixel(4, 4, image::Rgba([120, 140, 160, 255]));
    img.save(&shot).unwrap();

    let (tx, rx) = std::sync::mpsc::channel();
    let ops = super::Ops::spawn(e.clone(), dir.clone(), move |a| { let _ = tx.send(a); }, Arc::new(|| {}));
    let mut out = crate::page::Outbox::new(Some(ops));
    assert!(!out.quick_busy());
    out.send(super::Request::QuickSave {
        text: "草稿不能丢".into(), files: vec![dir.join("missing.png")], target: Some("main".into()),
    });
    out.send(super::Request::QuickSave {
        text: "速记想法\n第一段备注".into(),
        files: vec![shot.clone()],
        target: None,
    });
    let last = out.send(super::Request::QuickSave {
        text: "直接上主地图\n带一张图".into(),
        files: vec![shot],
        target: Some("main".into()),
    }).unwrap();
    assert!(out.quick_busy());
    drop(out.ops.take());

    let s = vault.snapshot();
    assert!(!s.nodes.values().any(|n| n.title == "草稿不能丢"));
    let replies: Vec<_> = rx.try_iter().collect();
    for ticket in replies.iter().filter_map(|a| a.ticket) {
        out.answered(ticket);
        assert_eq!(out.quick_busy(), ticket < last, "最后一条速记回复之前不能退出");
    }
    assert!(!out.quick_busy());
    assert!(replies.iter().any(|a| matches!(&a.reply, super::Reply::QuickRetry { text, files, target, .. }
        if text == "草稿不能丢" && files.len() == 1 && target.as_deref() == Some("main"))));
    assert!(replies.iter().any(|a| matches!(&a.reply, super::Reply::Said(msg) if msg.contains("收集盒"))));
    let inbox_node = s.nodes.values().find(|n| n.title == "速记想法").expect("收集盒速记已建卡");
    assert!(inbox_node.body.contains("第一段备注") && inbox_node.body.contains("../files/clip.png"));
    assert!(s.instances.iter().all(|i| i.node != inbox_node.id), "默认进收集盒不摆上白板");

    let board_node = s.nodes.values().find(|n| n.title == "直接上主地图").expect("主地图速记已建卡");
    assert!(s.instances.iter().any(|i| i.node == board_node.id), "选了主地图应一步摆上白板");

    drop(e);
    drop(vault);
    let _ = std::fs::remove_dir_all(&dir);
}
