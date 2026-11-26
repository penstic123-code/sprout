//! P7b 退出条件（roadmap P7b、design/organize.md），假模型跑：
//! 1. 同一批数据连续整理两次，第二次没有改动（确认了第一次的待确认之后）；
//! 2. 被拒绝的建议不再出现；
//! 3. 整理一轮可以一次撤销。
//! 顺带走一遍第二步：重复卡合并、两组互相引用的卡成主题，都先记成待确认，用 accept 执行。

use std::sync::Arc;

mod common;

use kb_ai::{organize, providers::FakeOrganize, Settings, SESSION_TITLE};
use kb_command::{Ctx, Engine};
use kb_domain::{Actor, Block, RelationStatus, Status};
use kb_store::Vault;
use serde_json::json;

#[test]
fn organize_twice_is_stable_rejections_stick_and_undo_is_one() {
    let dir = common::temp("organize-stable");
    let engine = Arc::new(Engine::new(Arc::new(Vault::open(&dir).unwrap()), kb_command::Settings::load(None).unwrap()));
    let user = Ctx::new(Actor::User);
    let mk = |title: &str, body: &str, status: &str| engine.exec("create", json!({ "title": title, "body": body, "status": status }), &user).unwrap()["id"].as_str().unwrap().to_string();
    // 一张已确认的旧卡和一张标题一样的新草稿：重复。
    let old = mk("所有权规则", "每个值只有一个所有者。", "confirmed");
    let dup = mk("所有权规则", "每个值只有一个所有者。\n\n离开作用域就释放。", "draft");
    // 两组互相引用的草稿：两个主题。
    for (a, b, c) in [("借用", "生命周期", "切片"), ("线程", "通道", "互斥锁")] {
        mk(a, &format!("见 [[{b}]] 和 [[{c}]]"), "draft");
        mk(b, &format!("见 [[{a}]] 和 [[{c}]]"), "draft");
        mk(c, &format!("见 [[{a}]] 和 [[{b}]]"), "draft");
    }
    let settings = Settings::load(Some(&dir)).unwrap();
    let session = || engine.store().sessions().unwrap().into_iter().find(|s| s.title == SESSION_TITLE).unwrap().id;

    // 第一次：草稿转正、提一条建议；合并和两个主题记成待确认，没执行。
    let r1 = organize(engine.clone(), Arc::new(FakeOrganize), Arc::new(FakeOrganize), &settings, &dir, &std::sync::atomic::AtomicBool::new(false)).unwrap();
    assert_eq!((r1.confirmed, r1.suggested, r1.held), (7, 1, 3), "{}", r1.summary);
    let snap = engine.store().snapshot();
    assert!(!snap.nodes.values().any(|n| n.kind == "topic" || n.status.retired()));

    // 用户逐条确认。
    let msg = engine.store().messages(session()).unwrap().pop().unwrap();
    for (i, b) in msg.blocks.iter().enumerate() {
        assert!(matches!(b, Block::Proposal { accepted: false, .. }));
        engine.exec("accept", json!({ "message": msg.id.to_string(), "index": i }), &user).unwrap();
    }
    let snap = engine.store().snapshot();
    let (old, dup) = (old.parse().unwrap(), dup.parse().unwrap());
    assert_eq!(snap.nodes[&dup].status, Status::Merged { into: old });
    assert!(snap.nodes[&old].body.contains("离开作用域就释放。"));
    assert_eq!(snap.nodes.values().filter(|n| n.kind == "topic").count(), 2);

    // 用户拒绝那条建议。
    let s = snap.relations.iter().find(|r| r.status == RelationStatus::Suggested).unwrap().clone();
    let (from, to) = (s.from.to_string(), s.to.to_string());
    engine.exec("reject_relation", json!({ "from": from, "to": to, "type": "related" }), &user).unwrap();

    // 第二次：结构稳定，什么都不改、什么都不提。
    let before = engine.store().snapshot();
    let r2 = organize(engine.clone(), Arc::new(FakeOrganize), Arc::new(FakeOrganize), &settings, &dir, &std::sync::atomic::AtomicBool::new(false)).unwrap();
    assert_eq!((r2.ops.len(), r2.held), (0, 0), "{}", r2.summary);
    assert_eq!(engine.store().snapshot().nodes, before.nodes);

    // 那两张卡回到草稿（正文没变）再整理：拒绝过的建议不再出现。
    for id in [&from, &to] {
        engine.exec("patch", json!({ "node": id, "status": "draft" }), &user).unwrap();
    }
    let before = engine.store().snapshot();
    let r3 = organize(engine.clone(), Arc::new(FakeOrganize), Arc::new(FakeOrganize), &settings, &dir, &std::sync::atomic::AtomicBool::new(false)).unwrap();
    assert_eq!(r3.suggested, 0);
    let snap = engine.store().snapshot();
    let edge = |st| snap.relations.iter().filter(|r| r.from == s.from && r.to == s.to && r.status == st).count();
    assert_eq!((edge(RelationStatus::Rejected), edge(RelationStatus::Suggested)), (1, 0));

    // 整轮一次撤销：倒着撤这轮的全部操作，回到整理前。
    assert!(!r3.ops.is_empty());
    for op in r3.ops.iter().rev() {
        engine.exec("undo", json!({ "op": op }), &user).unwrap();
    }
    // 关系在快照里的先后会因撤销重放而换位，按内容比。
    let after = engine.store().snapshot();
    let sorted = |s: &kb_domain::Snapshot| {
        let mut v: Vec<String> = s.relations.iter().map(|r| format!("{r:?}")).collect();
        v.sort();
        v
    };
    assert_eq!(after.nodes, before.nodes);
    assert_eq!(sorted(&after), sorted(&before));
    drop(engine);
    common::remove(dir);
}
