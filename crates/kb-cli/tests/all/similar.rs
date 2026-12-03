//! similar 和 organize 两个聊天命令（design/commands.md、chat-ai.md）。
//! similar：向量近邻在前、全文命中补后，不含自己和合并掉的卡，带 linked；向量没准备好时只有全文。
//! organize：没有软件的入口时说用不了，有入口时原样转述它的回答；放进 batch 或被整理会话的禁用名单挡掉。向量用写死分数的替身。

use std::sync::{Arc, Weak};

use crate::common;

use kb_command::{Ctx, Engine};
use kb_domain::{Actor, Hit, Id, Retriever, SearchMode, Store, StoreError, VectorStore};
use kb_store::Vault;
use serde_json::{json, Value};

/// 近邻固定是标题以"近"开头的卡，分数按标题里的数字递减。
struct Stub(Weak<Vault>);

impl Retriever for Stub {
    fn retrieve(&self, _: &str, _: usize, _: SearchMode) -> Result<Vec<Hit>, StoreError> {
        Ok(Vec::new())
    }
    fn similar(&self, id: Id, k: usize) -> Result<Vec<(Id, f32)>, StoreError> {
        let snap = self.0.upgrade().unwrap().snapshot();
        let mut v: Vec<_> = snap.nodes.values().filter(|n| n.id != id && n.title.starts_with('近')).map(|n| (n.id, 1.0 - 0.1 * n.title.chars().last().unwrap().to_digit(10).unwrap() as f32)).collect();
        v.sort_by(|a, b| b.1.total_cmp(&a.1));
        v.truncate(k);
        Ok(v)
    }
}

fn card(e: &Engine, title: &str) -> Id {
    e.exec("create", json!({ "title": title, "body": title, "status": "confirmed" }), &Ctx::new(Actor::User)).unwrap()["id"].as_str().unwrap().parse().unwrap()
}

fn ids(out: &Value) -> Vec<Id> {
    out["similar"].as_array().unwrap().iter().map(|h| h["id"].as_str().unwrap().parse().unwrap()).collect()
}

#[test]
fn similar_merges_vectors_and_text_skips_self_and_merged_and_marks_links() {
    let dir = common::temp("similar");
    let vault = Arc::new(Vault::open(&dir).unwrap());
    let engine = Engine::new(vault.clone(), kb_command::Settings::load(None).unwrap());
    let ai = Ctx::new(Actor::Ai);
    let me = card(&engine, "苹果树");
    let text_only = card(&engine, "苹果树的品种");
    let (n1, n2, gone) = (card(&engine, "近1"), card(&engine, "近2"), card(&engine, "近3"));
    engine.exec("merge", json!({ "keep": n1.to_string(), "drop": gone.to_string() }), &Ctx::new(Actor::User)).unwrap();
    engine.exec("connect", json!({ "from": me.to_string(), "to": n2.to_string(), "type": "related" }), &Ctx::new(Actor::User)).unwrap();
    let similar = |k: Value| engine.exec("similar", json!({ "card": me.to_string(), "k": k }), &ai).unwrap();

    // 向量没装：只有全文命中，没有分数。
    let out = similar(json!(5));
    assert_eq!(out["vectors"], json!(false));
    assert_eq!(ids(&out), vec![text_only]);
    assert!(out["similar"][0]["score"].is_null());

    // 装上：向量近邻按分数在前，全文命中补后；自己、合并掉的不出现；已有关系的带 linked。
    vault.set_retriever(Arc::new(Stub(Arc::downgrade(&vault))));
    let out = similar(json!(5));
    assert_eq!(out["vectors"], json!(true));
    assert_eq!(ids(&out), vec![n1, n2, text_only]);
    assert_eq!(out["similar"][0]["linked"], json!(false));
    assert_eq!(out["similar"][1]["linked"], json!(true));
    assert!(out["similar"][0]["score"].as_f64().unwrap() > out["similar"][1]["score"].as_f64().unwrap());
    // k 截断。
    assert_eq!(ids(&similar(json!(1))), vec![n1]);
}

#[test]
fn organize_needs_the_app_entry_and_is_blocked_in_batch_and_by_deny() {
    let dir = common::temp("organize-cmd");
    let engine = Engine::new(Arc::new(Vault::open(&dir).unwrap()), kb_command::Settings::load(None).unwrap());
    let ai = Ctx::new(Actor::Ai);
    // 没有软件（kb-cli、--fake）：说用不了。
    assert!(engine.exec("organize", json!({}), &ai).unwrap_err().to_string().contains("不能整理"));
    engine.set_organizer(Arc::new(|| Ok("started".into())));
    assert_eq!(engine.exec("organize", json!({}), &ai).unwrap()["organize"], json!("started"));
    // 整理会话的禁用名单、batch 都挡得住。
    let denied = Ctx { deny: vec!["organize".into()], ..Ctx::new(Actor::Ai) };
    assert!(engine.exec("organize", json!({}), &denied).is_err());
    assert!(engine.exec("batch", json!({ "commands": [{ "name": "organize", "args": {} }] }), &ai).is_err());
}
