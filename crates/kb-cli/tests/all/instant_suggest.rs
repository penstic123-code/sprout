//! 聊天里新建卡当场建议（design/space.md 枢纽怎么来）：假模型一轮建两张卡，
//! 每张卡按本地近邻写 suggested 关系（不超过设置的条数、低于把握下限的不写）；整轮一次撤销连建议一起撤；被拒绝的边不再提。
//! 向量检索用写死分数的替身（真模型要下载，且向量是后台异步算的）。

use std::sync::{atomic::AtomicBool, Arc, Weak};

use crate::common;

use kb_ai::{instant_suggest, providers::{call, text, Fake}, Chat, SessionEvent, Settings, Status};
use kb_command::{Ctx, Engine};
use kb_domain::{Actor, Hit, Id, RelationStatus, Retriever, SearchMode, Store, StoreError, VectorStore};
use kb_store::Vault;
use serde_json::json;

/// 每张卡的近邻都是"旧"字开头的卡，分数由标题定。
struct Stub(Weak<Vault>);

impl Retriever for Stub {
    fn retrieve(&self, _: &str, _: usize, _: SearchMode) -> Result<Vec<Hit>, StoreError> {
        Ok(Vec::new())
    }
    fn similar(&self, id: Id, k: usize) -> Result<Vec<(Id, f32)>, StoreError> {
        let snap = self.0.upgrade().unwrap().snapshot();
        let score = |t: &str| ["旧甲", "旧乙", "旧丙", "旧丁", "旧戊"].iter().position(|x| *x == t).map(|i| [0.95f32, 0.9, 0.85, 0.8, 0.5][i]);
        let mut v: Vec<_> = snap.nodes.values().filter(|n| n.id != id).filter_map(|n| Some((n.id, score(&n.title)?))).collect();
        v.sort_by(|a, b| b.1.total_cmp(&a.1));
        v.truncate(k);
        Ok(v)
    }
}

#[test]
fn chat_created_cards_get_instant_suggestions_capped_undoable_and_rejections_stick() {
    let dir = common::temp("instant-suggest");
    let vault = Arc::new(Vault::open(&dir).unwrap());
    vault.set_retriever(Arc::new(Stub(Arc::downgrade(&vault))));
    let engine = Arc::new(Engine::new(vault.clone(), kb_command::Settings::load(None).unwrap()));
    let user = Ctx::new(Actor::User);
    for t in ["旧甲", "旧乙", "旧丙", "旧丁", "旧戊"] {
        engine.exec("create", json!({ "title": t, "body": t, "status": "confirmed" }), &user).unwrap();
    }
    let settings = Settings::load(Some(&dir)).unwrap();
    assert_eq!(settings.ai.instant_suggest, 3);
    let script = vec![
        vec![
            text("建两张卡。"),
            call("a", "create", json!({ "title": "新A", "body": "x" })),
            // 第二张在 batch 里建（同一批里的 create 也算）。
            call("b", "batch", json!({ "commands": [{ "name": "create", "args": { "title": "新B", "body": "y" } }] })),
        ],
        vec![text("好了。")],
    ];
    let chat = Chat::new(engine.clone(), Arc::new(Fake::new(script)), Arc::new(Fake::new(vec![])), &settings).unwrap();
    let session = chat.new_session("测试").unwrap();
    let mut action = Vec::new();
    let status = chat.run(session, None, "建两张卡", &AtomicBool::new(false), &mut |e| {
        if let SessionEvent::Action(ops) = e {
            action = ops;
        }
    });
    assert_eq!(status, Status::Finished);

    // 每张新卡恰好 3 条建议：甲乙丙（丁排第四超出条数，戊低于把握下限），带来源、把握是相似度。
    let snap = engine.store().snapshot();
    let id = |t: &str| snap.nodes.values().find(|n| n.title == t).unwrap().id;
    for new in ["新A", "新B"] {
        let to: Vec<_> = snap.relations.iter().filter(|r| r.from == id(new) && r.status == RelationStatus::Suggested).map(|r| (snap.nodes[&r.to].title.clone(), r.confidence())).collect();
        let mut names: Vec<&str> = to.iter().map(|t| t.0.as_str()).collect();
        names.sort();
        let mut want = ["旧甲", "旧乙", "旧丙"];
        want.sort();
        assert_eq!(names, want);
        assert!(to.iter().all(|t| t.1 >= 0.85));
        assert!(snap.relations.iter().filter(|r| r.from == id(new)).all(|r| r.source.as_ref().is_some_and(|s| s.by == Actor::Ai && s.evidence.starts_with("from: chat"))));
    }
    assert_eq!(snap.relations.len(), 6);

    drop(chat);
    // 整轮一次撤销（倒着撤这一轮的操作）：两张卡和 6 条建议一起没了。
    for op in action.iter().rev() {
        engine.exec("undo", json!({ "ops": [op] }), &user).unwrap();
    }
    let end = engine.store().snapshot();
    assert_eq!((end.nodes.len(), end.relations.len()), (5, 0));

    // 被拒绝的边不再提：再来一轮建新C，用户拒绝新C→旧甲后对新C再取一次当场建议，旧甲不回来（旧丁补上空位）。
    let chat = Chat::new(engine.clone(), Arc::new(Fake::new(vec![vec![call("c", "create", json!({ "title": "新C", "body": "z" }))], vec![text("好了。")]])), Arc::new(Fake::new(vec![])), &settings).unwrap();
    chat.run(session, None, "再建一张", &AtomicBool::new(false), &mut |_| {});
    let c = engine.store().snapshot().nodes.values().find(|n| n.title == "新C").unwrap().id;
    let jia = engine.store().snapshot().nodes.values().find(|n| n.title == "旧甲").unwrap().id;
    engine.exec("reject_relation", json!({ "from": c.to_string(), "to": jia.to_string(), "type": "related" }), &user).unwrap();
    let ctx = Ctx { session: Some(session.to_string()), ..Ctx::new(Actor::Ai) };
    let more = instant_suggest::run(&engine, &ctx, &[c], &settings.ai);
    let snap = engine.store().snapshot();
    let edge = |s: RelationStatus| snap.relations.iter().filter(|r| r.from == c && r.to == jia && r.status == s).count();
    assert_eq!((edge(RelationStatus::Rejected), edge(RelationStatus::Suggested)), (1, 0));
    assert_eq!(more.len(), 1);
    drop((chat, engine, vault));
    common::remove(dir);
}
