//! 闪卡复习（roadmap P12）：记一次复习能读回来，连着的进度一起撤销；卡包树从 Markdown 重建不丢，删卡包往上一层走、撤销全回来。

use std::sync::Arc;

use kb_command::{Ctx, Engine};
use kb_domain::{deck::{self, Mark}, progress::Progress, Actor, Id};
use kb_store::Vault;
use serde_json::{json, Value};

use crate::common;
use common::{remove, temp};

#[test]
fn review_round_trip_and_undo() {
    let dir = temp("recall");
    let e = Engine::new(Arc::new(Vault::open(&dir).unwrap()), kb_command::Settings::load(None).unwrap());
    let ctx = Ctx::new(Actor::User);
    let run = |name: &str, args: Value| e.exec(name, args, &ctx);
    run("create", json!({ "title": "甲", "body": "甲的正文" })).unwrap();
    run("create", json!({ "title": "乙", "body": "乙的正文" })).unwrap();
    run("place", json!({ "node": "甲", "region": "板", "new": true, "pos": [0.0, 0.0] })).unwrap();
    run("flashcard", json!({ "nodes": ["甲", "乙"], "on": true })).unwrap();
    let made = run("update_progress", json!({ "title": "甲", "track": "learning", "region": "板", "state": "introduced", "evidence_kind": "message", "evidence": "讲过" })).unwrap();
    let comp: Id = made["component"].as_str().unwrap().parse().unwrap();
    let progress = |e: &Engine| serde_json::from_str::<Progress>(&e.store().snapshot().components[&comp].data).unwrap();
    assert_eq!(run("review_queue", json!({})).unwrap()["new_total"], 2);

    let first = run("review", json!({ "node": "甲", "grade": "good", "progress": comp })).unwrap();
    let second = run("review", json!({ "node": "甲", "grade": "good" })).unwrap();
    // 读回来：最新一条是第二次，稳定度在第一次的基础上算。
    let last = e.store().last_reviews().unwrap();
    assert_eq!(last.len(), 1);
    assert_eq!(json!(last[0].due), second["due"]);
    assert_eq!(progress(&e).evidence.len(), 2);
    assert_eq!(run("review_queue", json!({})).unwrap()["new_total"], 1);

    // 后来又复习过，前一次不能单独撤销。
    assert!(run("undo", json!({ "ops": [first["op"]] })).is_err());
    run("undo", json!({ "ops": [second["op"]] })).unwrap();
    assert_eq!(json!(e.store().last_reviews().unwrap()[0].due), first["due"]);
    run("undo", json!({ "ops": [first["op"]] })).unwrap();
    assert!(e.store().last_reviews().unwrap().is_empty());
    assert_eq!(progress(&e).evidence.len(), 1);
    drop(e);
    remove(dir);
}

/// 卡包、子卡包、颜色、卡的归属全在 Markdown 里：删掉数据库重建后 `decks` 一模一样。
/// 删顶层卡包：卡回收集盒、子卡包成顶层并继承颜色；一次撤销全回来。
#[test]
fn decks_survive_rebuild_and_delete_undo() {
    let dir = temp("decks");
    let open = |d: &std::path::Path| Engine::new(Arc::new(Vault::open(d).unwrap()), kb_command::Settings::load(None).unwrap());
    let ctx = Ctx::new(Actor::User);
    let e = open(&dir);
    let run = |e: &Engine, name: &str, args: Value| e.exec(name, args, &ctx).unwrap();
    // 只读结果带着当时的 rev，重建和撤销后会变，比较时去掉。
    let decks = |e: &Engine| {
        let mut v = run(e, "decks", json!({}));
        v.as_object_mut().unwrap().remove("rev");
        v
    };
    let jp = run(&e, "deck_create", json!({ "title": "日语" }))["id"].clone();
    let n3 = run(&e, "deck_create", json!({ "title": "N3 语法", "parent": jp }))["id"].clone();
    for (t, deck) in [("は和が", &jp), ("ように", &n3)] {
        run(&e, "create", json!({ "title": t, "body": "答" }));
        run(&e, "flashcard", json!({ "nodes": [t], "on": true, "deck": deck }));
    }
    run(&e, "create", json!({ "title": "散卡", "body": "答" }));
    run(&e, "flashcard", json!({ "nodes": ["散卡"], "on": true }));
    run(&e, "propose_card", json!({ "question": "AI 问", "answer": "AI 答", "source": "散卡", "deck": n3 }));
    let before = decks(&e);
    assert_eq!(before["decks"][0]["total"], 2, "顶层含子卡包");
    assert_eq!(before["decks"][1]["color"], before["decks"][0]["color"], "子卡包跟上层的颜色");
    assert_eq!(before["inbox"]["total"], 1);
    assert_eq!(run(&e, "deck_cards", json!({ "deck": n3 }))["suggested"][0]["source"]["title"], "散卡");

    drop(e);
    std::fs::remove_file(dir.join(".kb").join("kb.sqlite")).unwrap();
    let e = open(&dir);
    assert_eq!(decks(&e), before, "从 Markdown 重建后卡包树不变");

    let del = run(&e, "deck_delete", json!({ "deck": "日语" }));
    let after = decks(&e);
    assert_eq!(after["decks"].as_array().unwrap().len(), 1);
    assert_eq!(after["decks"][0]["parent"], Value::Null, "子卡包成顶层");
    assert_eq!(after["decks"][0]["color"], before["decks"][0]["color"], "继承被删包的颜色");
    assert_eq!(after["inbox"]["total"], 2, "顶层卡包的卡回收集盒");
    run(&e, "undo", json!({ "ops": [del["op"]] }));
    assert_eq!(decks(&e), before, "撤销一次全回来");
    drop(e);
    remove(dir);
}

/// 卡包层数不限：带着子卡包的整串能搬进别的包，计数和复习含所有下层；放进自己或自己下面（隔几层也一样）挡住；
/// 搬进去、搬回顶层（回顶层的补上原来看到的颜色）各一次撤销往返。
#[test]
fn deck_move_nests_any_depth_without_cycles_and_undoes() {
    let dir = temp("deck-move");
    let e = Engine::new(Arc::new(Vault::open(&dir).unwrap()), kb_command::Settings::load(None).unwrap());
    let ctx = Ctx::new(Actor::User);
    let run = |name: &str, args: Value| e.exec(name, args, &ctx).unwrap();
    let decks = || run("decks", json!({}))["decks"].clone();
    let make = |title: &str, parent: Option<&Value>| run("deck_create", json!({ "title": title, "parent": parent }))["id"].clone();
    // 甲 / 丙 / 丁 / 戊 一串四层，乙单独在顶层；卡放在最深的戊里。
    let a = make("甲", None);
    let b = make("乙", None);
    let c = make("丙", Some(&a));
    let d = make("丁", Some(&c));
    let deep = make("戊", Some(&d));
    run("create", json!({ "title": "深处的卡", "body": "答" }));
    run("flashcard", json!({ "nodes": ["深处的卡"], "on": true, "deck": deep }));
    let before = decks();
    for (m, to) in [(&a, &a), (&a, &c), (&a, &deep), (&c, &deep)] {
        assert!(e.exec("deck_move", json!({ "move_deck": m, "deck": to }), &ctx).is_err(), "{m} -> {to}");
    }
    assert_eq!(decks(), before);

    let nest = run("deck_move", json!({ "move_deck": a, "deck": b }));
    assert_eq!(decks()[0]["parent"], b);
    assert_eq!(decks()[1]["total"], 1, "隔了四层的卡也算进最上面那包");
    assert_eq!(run("review_queue", json!({ "deck": b }))["new_total"], 1);
    run("undo", json!({ "ops": [nest["op"]] }));
    assert_eq!(decks(), before);

    let out = run("deck_move", json!({ "move_deck": c }));
    assert_eq!((&decks()[2]["parent"], &decks()[2]["color"]), (&Value::Null, &before[0]["color"]));
    run("undo", json!({ "ops": [out["op"]] }));
    assert_eq!(decks(), before);
    drop(e);
    remove(dir);
}

/// 一篇笔记装几张卡：第一次复习在同一次操作里给那段补 `^id`，一次撤销 id 和记录一起回去；
/// 再评一次后在软件外改这篇、重开库，复习记录按 (笔记, 卡片 id) 还对得上。
#[test]
fn card_id_written_with_review_and_kept() {
    let dir = temp("cards");
    let open = |d: &std::path::Path| Engine::new(Arc::new(Vault::open(d).unwrap()), kb_command::Settings::load(None).unwrap());
    let ctx = Ctx::new(Actor::User);
    let run = |e: &Engine, name: &str, args: Value| e.exec(name, args, &ctx);
    let e = open(&dir);
    let body = "首都::北京\n\n哪些是质数？\n- (x) 2\n- 4";
    run(&e, "create", json!({ "title": "杂记", "body": body })).unwrap();
    run(&e, "flashcard", json!({ "nodes": ["杂记"], "on": true })).unwrap();
    let q = run(&e, "review_queue", json!({})).unwrap();
    assert_eq!(q["new_total"], 2);
    assert_eq!((q["new"][1]["type"].as_str(), q["new"][1]["question"].as_str()), (Some("choice"), Some("哪些是质数？")));
    let key = q["new"][0]["card"].as_str().unwrap().to_string();
    assert!(key.starts_with('#'));
    let text = |e: &Engine| e.store().snapshot().nodes.values().find(|n| n.title == "杂记").unwrap().body.clone();

    let done = run(&e, "review", json!({ "node": "杂记", "card": key, "grade": "good" })).unwrap();
    let id = done["card"].as_str().unwrap().to_string();
    assert_eq!(text(&e), format!("首都::北京 ^{id}\n\n哪些是质数？\n- (x) 2\n- 4"));
    assert_eq!(run(&e, "card", json!({ "node": "杂记", "card": id })).unwrap()["answer"], "北京");
    run(&e, "undo", json!({ "ops": [done["op"]] })).unwrap();
    assert_eq!(text(&e), body, "一次撤销 id 也回去");
    assert!(e.store().last_reviews().unwrap().is_empty());

    let done = run(&e, "review", json!({ "node": "杂记", "card": key, "grade": "good" })).unwrap();
    let id = done["card"].as_str().unwrap().to_string();
    // 另一张评过后有了 id，旧的临时键就对不上了，页面要重新取。
    let other = json!({ "node": "杂记", "card": q["new"][1]["card"], "grade": "good" });
    run(&e, "review", other.clone()).unwrap();
    assert_eq!(run(&e, "review", other).unwrap_err().to_string(), "卡已改动");
    drop(e);
    let file = std::fs::read_dir(dir.join("notes")).unwrap().map(|f| f.unwrap().path()).find(|p| p.to_string_lossy().contains("杂记")).unwrap();
    let md = std::fs::read_to_string(&file).unwrap();
    std::fs::write(&file, md.replace(&format!("首都::北京 ^{id}"), &format!("新加的::一张\n\n首都::北京（改了字） ^{id}"))).unwrap();
    let e = open(&dir);
    let cards = run(&e, "deck_cards", json!({})).unwrap()["cards"].clone();
    let mine = cards.as_array().unwrap().iter().find(|c| c["card"] == id.as_str()).unwrap();
    assert_eq!((mine["state"].as_str(), mine["question"].as_str()), (Some("learning"), Some("首都")));
    assert_eq!(cards.as_array().unwrap().len(), 3);
    assert_eq!(run(&e, "decks", json!({})).unwrap()["inbox"]["total"], 3, "数卡，不数笔记");
    drop(e);
    remove(dir);
}

/// 界面一次点"全部收下 / 不要"发的是一个 batch：整批一次撤销回到待收（聊天栏、闪卡页待收清单走同一条路）。
#[test]
fn accept_reject_batch_undoes_as_one() {
    let dir = temp("recall-suggest");
    let e = Engine::new(Arc::new(Vault::open(&dir).unwrap()), kb_command::Settings::load(None).unwrap());
    let user = Ctx::new(Actor::User);
    let ai = Ctx::new(Actor::Ai);
    let ids: Vec<String> = ["甲问", "乙问"].iter().map(|q| e.exec("propose_card", json!({ "question": q, "answer": "答" }), &ai).unwrap()["id"].as_str().unwrap().to_string()).collect();
    let marks = |e: &Engine| deck::cards(&e.store().snapshot()).into_iter().map(|c| c.1).collect::<Vec<_>>();
    let both = |name: &str| json!({ "commands": ids.iter().map(|n| json!({ "name": name, "args": { "node": n } })).collect::<Vec<_>>() });
    let done = e.exec("batch", both("accept_card"), &user).unwrap();
    assert_eq!(marks(&e), [Mark::Card, Mark::Card]);
    e.exec("undo", json!({ "ops": [done["op"]] }), &user).unwrap();
    assert_eq!(marks(&e), [Mark::Suggested, Mark::Suggested]);
    let gone = e.exec("batch", both("reject_card"), &user).unwrap();
    assert!(marks(&e).is_empty());
    e.exec("undo", json!({ "ops": [gone["op"]] }), &user).unwrap();
    assert_eq!(marks(&e), [Mark::Suggested, Mark::Suggested]);
    drop(e);
    remove(dir);
}
