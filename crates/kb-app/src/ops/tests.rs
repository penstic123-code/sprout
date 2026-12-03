//! 命令线程的测试：撤销分组、建卡、拖动落点、AI 一轮的撤回。

use std::sync::Arc;

use kb_command::{Ctx, Engine};
use kb_domain::{Actor, Id, Instance, RelationKind, Snapshot, Store};
use serde_json::{json, Value};

fn id(v: &Value, k: &str) -> Id {
    v[k].as_str().unwrap().parse().unwrap()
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
    chat.run(session, None, "讲讲", &AtomicBool::new(false), &mut |ev| {
        // 同 chat/mod.rs `poll`：这一轮的 Action 原样变成 Record。
        if let SessionEvent::Action(ops) = ev {
            record = Some(super::Request::Record(ops));
        }
    });
    let state = |s: &Snapshot| (s.nodes.contains_key(&b), inst(s, ai).pos, s.nodes.values().any(kb_domain::demo::is_demo));
    assert_eq!(state(&vault.snapshot()), (false, [120.0, 60.0], true), "这一轮的三件事都做了");
    let (tx, _rx) = std::sync::mpsc::channel();
    let brain = crate::ai::Ai::new(e.clone(), dir.clone(), Arc::new(|| {}));
    let mut w = super::Worker { engine: e.clone(), ai: brain, vault: dir.clone(), history: super::history::History::default(), timer: crate::organize_timer::Timer::new(), gate: std::sync::Arc::new(crate::organize_gate::Gate::new(tx.clone())), back: tx, jobs: Default::default(), view: Default::default(), failed: Default::default() };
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
    w.handle(super::Request::Draft);
    w.handle(super::Request::Revert(redone));
    assert_eq!(state(&vault.snapshot()), (true, [0.0, 0.0], false), "撤回整轮，删掉的回来");
    assert_eq!((w.history.undo.len(), w.history.redo.len()), (1, 1), "撤销栈只剩草稿；撤回的整轮进重做栈，还能做回来");
    drop((w, chat));
    std::fs::remove_dir_all(&dir).ok();
}

/// 自发请求（撤出撤销栈、整理、导入导出进度）的回复不占 pending；界面请求的回复占。下溢会让快照永远换不上。
#[test]
fn push_replies_skip_pending() {
    assert!(super::Reply::AiChanged(None).is_push());
    assert!(!super::Reply::Done.is_push());
    assert!(!super::Reply::Failed("x".into()).is_push());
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
    let (tx, _rx) = std::sync::mpsc::channel();
    let brain = crate::ai::Ai::new(e.clone(), dir.clone(), Arc::new(|| {}));
    let mut w = super::Worker { engine: e.clone(), ai: brain, vault: dir.clone(), history: super::history::History::default(), timer: crate::organize_timer::Timer::new(), gate: std::sync::Arc::new(crate::organize_gate::Gate::new(tx.clone())), back: tx, jobs: Default::default(), view: Default::default(), failed: Default::default() };
    w.handle(super::Request::act("create", json!({ "title": "甲" })));
    let op = w.history.undo.last().unwrap()[0].clone();
    w.handle(super::Request::act("create", json!({ "title": "乙" })));
    w.handle(super::Request::act("undo", json!({ "ops": [op] })));
    assert_eq!((w.history.undo.len(), w.history.redo.len()), (1, 1), "撤掉的出撤销栈进重做栈，撤销本身不入栈");
    w.handle(super::Request::Undo);
    assert_eq!((w.history.undo.len(), w.history.redo.len()), (0, 2), "Ctrl+Z 还能继续撤");
    drop(w);
    std::fs::remove_dir_all(&dir).ok();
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
    let say = |ai: &mut Ai| ai.say(None, None, "你好".into(), Default::default());
    // 后台还没查回来：检查中。
    assert!(matches!(say(&mut ai), Err(SayError::NoModel(m)) if m == "正在检查连接"));
    // 查回来了但没装：说没找到。
    ai.set_logins([kb_ai::State::Missing, kb_ai::State::Missing]);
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
