//! review：记一次闪卡自评，按 FSRS 排下次复习（roadmap P12，design/recall.md）。
//! 只有闪卡（`flashcard: true`）能评，三档。公式在 kb-domain recall.rs；这里只取上一次的状态、组装 Change。给了 progress 就在同一次操作里写回学习进度（复用 update_progress），一次撤销两样都回去。
//! 卡还没有卡片 id（card.rs）时，第一次复习在同一次操作里给它那段末尾补 ` ^xxxx`：身份从此跟着 id 走，一次撤销 id 和记录一起回去。读的时候从不写 id。

use kb_domain::{
    card,
    deck::Mark,
    recall::{self, Grade},
    Change,
};
use serde::Deserialize;
use serde_json::{json, Value};

use crate::{
    clock::now,
    command::*,
    flashcards::{card_id, find_card},
    ids::new_id,
};

use super::update_progress::UpdateProgress;

pub struct Review;

#[derive(Deserialize)]
struct Args {
    node: String,
    #[serde(default)]
    card: String,
    grade: Grade,
    progress: Option<String>,
    /// 复习中退回改评：复用原最新复习记录槽位原地重算，不动笔记正文里的 `^id` 锚点，避免同笔记多卡改评冲突。
    #[serde(default)]
    regrade: bool,
    /// 改评时传入该卡本轮首次评分前的历史复习状态快照；None 表示本轮前为新卡。
    #[serde(default)]
    before_state: Option<recall::Review>,
}

impl Command for Review {
    fn name(&self) -> &'static str {
        "review"
    }

    fn traits(&self) -> Traits {
        Traits { reads_store: true, user_only: true, ..Traits::default() }
    }

    fn schema(&self) -> Value {
        obj(
            "记一次闪卡复习：用户看了标题、回想、揭开后自己评的分。按记忆曲线排下次复习。分数只能来自用户本人，不要替用户评。",
            &[
                ("node", id("闪卡笔记 id 或标题")),
                ("card", string("笔记里的哪张卡（review_queue / deck_cards 给的 card）；整篇一张卡时省略")),
                ("grade", one_of("用户自评：again 忘了，hard 模糊（想起来但吃力），good 记得", &["again", "hard", "good"])),
                ("progress", id("要一起更新的学习进度组件 id，可省略")),
                ("regrade", boolean("是否改评本轮刚评过的卡（原地重算不重插 ^id），可省略")),
            ],
            &["node", "grade"],
        )
    }

    fn plan(&self, cx: &Cx, args: Value) -> Result<Plan, String> {
        let a: Args = parse_args(args)?;
        let (node, mark) = card_id(cx.snap, &a.node)?;
        if mark != Mark::Card {
            return Err("待收的卡要先收下才能复习".into());
        }
        let c = find_card(cx.snap, node, &a.card)?;
        let mut changes = Vec::new();
        let key = match c.tail {
            Some(_) => {
                let before = cx.snap.note(node).expect("card_id 已确认节点存在");
                let id = card::fresh_id(&before.node.body, || new_id().0 as u64);
                let mut after = before.clone();
                after.node.body = c.with_id(&before.node.body, &id).expect("有 tail");
                changes.push(Change::Note { before: Some(before), after: Some(after) });
                id
            }
            None => c.key,
        };
        let current_last = cx.store.last_reviews().map_err(|e| e.to_string())?.into_iter().find(|r| r.node == node && r.card == key);
        let (before_state, review_change) = if a.regrade {
            let rid = current_last.as_ref().map_or_else(new_id, |r| r.id);
            let r = recall::schedule(&cx.settings.recall.fsrs, a.before_state.as_ref(), rid, node, key.clone(), a.grade, now());
            (a.before_state, (r.clone(), Change::Review { before: current_last, after: Some(r) }))
        } else {
            let r = recall::schedule(&cx.settings.recall.fsrs, current_last.as_ref(), new_id(), node, key.clone(), a.grade, now());
            (current_last, (r.clone(), Change::Review { before: None, after: Some(r) }))
        };
        let (r, rev_change) = review_change;
        let out = json!({ "node": node, "card": key, "due": r.due, "stability": r.stability, "before_state": before_state });
        if let Some(p) = a.progress {
            let state = recall::progress_state(&r, cx.settings.recall.verified_days);
            let note = format!("复习「{}」自评 {}", cx.snap.nodes[&node].title, json!(a.grade).as_str().unwrap_or_default());
            let args = json!({ "component": p, "state": state.key(), "evidence_kind": "self_report", "evidence": note });
            changes.extend(UpdateProgress.plan(cx, args)?.changes);
        }
        changes.push(rev_change);
        Ok(Plan::write(changes, out))
    }
}

#[cfg(test)]
mod tests {
    use std::{collections::HashMap, path::Path, sync::{Arc, Mutex}};

    use kb_domain::{
        board::MapView,
        card,
        extract::{Attachment, FilePage, FileStamp, Page},
        recall::{Grade, Review},
        Actor, Change, Excerpt, HiddenPair, HiddenQuery, Hit, Id, Key,
        Message, OpRecord, Operation, SearchMode, Session, Snapshot, Store, StoreError, Tokens,
        Usage, UsageDay,
    };
    use serde_json::json;

    use crate::{commands::tests::MemStore, Ctx, Engine, Settings};

    /// 包一层记录 `Change::Review` 的内存库，方便测试同一笔记多卡改评与 `last_reviews()` 同步。
    #[derive(Default)]
    struct ReviewStore {
        inner: MemStore,
        reviews: Mutex<HashMap<(Id, String), Review>>,
    }

    impl Store for ReviewStore {
        fn snapshot(&self) -> Arc<Snapshot> { self.inner.snapshot() }
        fn apply(&self, op: Operation) -> Result<u64, StoreError> {
            let changes = op.changes.clone();
            let rev = self.inner.apply(op)?;
            let mut g = self.reviews.lock().unwrap();
            for ch in changes {
                if let Change::Review { before, after } = ch {
                    match after {
                        Some(r) => { g.insert((r.node, r.card.clone()), r); }
                        None => { if let Some(b) = before { g.remove(&(b.node, b.card)); } }
                    }
                }
            }
            Ok(rev)
        }
        fn search(&self, query: &str, limit: usize) -> Result<Vec<Id>, StoreError> { self.inner.search(query, limit) }
        fn retrieve(&self, query: &str, limit: usize, mode: SearchMode) -> Result<Vec<Hit>, StoreError> { self.inner.retrieve(query, limit, mode) }
        fn similar(&self, id: Id, k: usize) -> Result<Vec<(Id, f32)>, StoreError> { self.inner.similar(id, k) }
        fn embed_concepts(&self) -> Result<(), StoreError> { self.inner.embed_concepts() }
        fn hidden_pairs(&self, sources: &[Id], q: &HiddenQuery) -> Result<Vec<HiddenPair>, StoreError> { self.inner.hidden_pairs(sources, q) }
        fn concept_hashes(&self) -> Result<HashMap<Id, u64>, StoreError> { self.inner.concept_hashes() }
        fn put_concepts(&self, put: Vec<(Id, u64, String, Vec<String>)>, remove: Vec<Id>) -> Result<(), StoreError> { self.inner.put_concepts(put, remove) }
        fn gist(&self, id: Id, hash: u64) -> Result<Option<String>, StoreError> { self.inner.gist(id, hash) }
        fn put_gists(&self, put: Vec<(Id, u64, String, String)>, remove: Vec<Id>) -> Result<(), StoreError> { self.inner.put_gists(put, remove) }
        fn op(&self, id: &str) -> Result<Option<OpRecord>, StoreError> { self.inner.op(id) }
        fn ops_after(&self, rev: u64) -> Result<Vec<OpRecord>, StoreError> { self.inner.ops_after(rev) }
        fn readable_ops_after(&self, rev: u64) -> Result<Vec<OpRecord>, StoreError> { self.inner.readable_ops_after(rev) }
        fn conflicts_after(&self, rev: u64, keys: &[Key]) -> Result<Vec<String>, StoreError> { self.inner.conflicts_after(rev, keys) }
        fn sessions(&self) -> Result<Vec<Session>, StoreError> { self.inner.sessions() }
        fn messages(&self, session: Id) -> Result<Vec<Message>, StoreError> { self.inner.messages(session) }
        fn last_reviews(&self) -> Result<Vec<Review>, StoreError> { Ok(self.reviews.lock().unwrap().values().cloned().collect()) }
        fn add_usage(&self, u: Usage) -> Result<(), StoreError> { self.inner.add_usage(u) }
        fn backup_db(&self, dest: &Path, then: Box<dyn FnOnce() -> Result<(), String> + Send>) -> Result<(), StoreError> { self.inner.backup_db(dest, then) }
        fn last_usage(&self, session: Id, task: &str) -> Result<Option<Tokens>, StoreError> { self.inner.last_usage(session, task) }
        fn usage_days(&self, days: u32) -> Result<Vec<UsageDay>, StoreError> { self.inner.usage_days(days) }
        fn import_file(&self, file: kb_domain::Import) -> Result<String, StoreError> { self.inner.import_file(file) }
        fn claim_stem(&self, id: Id, title: &str) -> Result<String, StoreError> { self.inner.claim_stem(id, title) }
        fn file_stems(&self) -> Result<HashMap<Id, String>, StoreError> { self.inner.file_stems() }
        fn short_ids(&self, ids: &[Id]) -> Result<Vec<u32>, StoreError> { self.inner.short_ids(ids) }
        fn long_id(&self, short: u32) -> Result<Option<Id>, StoreError> { self.inner.long_id(short) }
        fn excerpts(&self, book: Id) -> Result<Vec<(Id, Excerpt)>, StoreError> { self.inner.excerpts(book) }
        fn readings(&self) -> Result<Vec<(Id, String)>, StoreError> { self.inner.readings() }
        fn set_reading(&self, book: Id, pos: &str) -> Result<(), StoreError> { self.inner.set_reading(book, pos) }
        fn map_views(&self) -> Result<Vec<MapView>, StoreError> { self.inner.map_views() }
        fn map_view(&self, map: &str) -> Result<Option<MapView>, StoreError> { self.inner.map_view(map) }
        fn set_map_view(&self, view: &MapView) -> Result<(), StoreError> { self.inner.set_map_view(view) }
        fn has_extract(&self, hash: u64) -> Result<bool, StoreError> { self.inner.has_extract(hash) }
        fn extract(&self, hash: u64) -> Result<Vec<Page>, StoreError> { self.inner.extract(hash) }
        fn extract_stamps(&self) -> Result<HashMap<String, FileStamp>, StoreError> { self.inner.extract_stamps() }
        fn attachments(&self, node: Option<Id>) -> Result<Vec<Attachment>, StoreError> { self.inner.attachments(node) }
        fn take_attachment_dirty(&self) -> Vec<Id> { self.inner.take_attachment_dirty() }
        fn attachment_hit(&self, node: Id, query: &str) -> Result<Option<(FilePage, String)>, StoreError> { self.inner.attachment_hit(node, query) }
        fn put_extract(&self, name: &str, stamp: FileStamp, hash: u64, pages: Option<Vec<Page>>) -> Result<(), StoreError> { self.inner.put_extract(name, stamp, hash, pages) }
    }

    #[test]
    fn regrade_two_new_cards_in_same_note_never_conflicts() {
        let store = Arc::new(ReviewStore::default());
        let engine = Engine::new(store.clone(), Settings::load(None).unwrap());
        let ctx = Ctx::new(Actor::User);

        let note: Id = engine
            .exec("create", json!({ "title": "多卡笔记", "body": "第一问 :: 一\n\n第二问 :: 二", "props": "flashcard: true" }), &ctx)
            .unwrap()["id"]
            .as_str()
            .unwrap()
            .parse()
            .unwrap();
        let initial_cards = card::cards("多卡笔记", &store.snapshot().nodes[&note].body);
        assert_eq!(initial_cards.len(), 2);
        let temp1 = initial_cards[0].key.clone();
        let temp2 = initial_cards[1].key.clone();

        // 先依次对第 1、第 2 张新卡首次评分（都会往同一篇笔记正文写入 ^id）。
        let r1 = engine.exec("review", json!({ "node": note.to_string(), "card": temp1, "grade": "again" }), &ctx).unwrap();
        let perm1 = r1["card"].as_str().unwrap().to_string();
        assert!(!perm1.starts_with('#'));
        assert!(r1["before_state"].is_null());

        let r2 = engine.exec("review", json!({ "node": note.to_string(), "card": temp2, "grade": "good" }), &ctx).unwrap();
        let perm2 = r2["card"].as_str().unwrap().to_string();
        assert!(!perm2.starts_with('#'));

        // 若直接 undo op1 会因 op2 改过同一篇笔记正文而报 conflicts_after；改评走 regrade: true 应 100% 成功且不破坏 ^id。
        let re1 = engine
            .exec("review", json!({ "node": note.to_string(), "card": perm1, "grade": "good", "regrade": true, "before_state": r1["before_state"] }), &ctx)
            .unwrap();
        assert_eq!(re1["card"].as_str().unwrap(), perm1);
        let re2 = engine
            .exec("review", json!({ "node": note.to_string(), "card": perm1, "grade": "hard", "regrade": true, "before_state": r1["before_state"] }), &ctx)
            .unwrap();
        assert_eq!(re2["card"].as_str().unwrap(), perm1);

        let reviews = store.last_reviews().unwrap();
        let got1 = reviews.iter().find(|r| r.node == note && r.card == perm1).unwrap();
        let got2 = reviews.iter().find(|r| r.node == note && r.card == perm2).unwrap();
        assert_eq!(got1.grade, Grade::Hard);
        assert_eq!(got2.grade, Grade::Good);
        let latest_cards = card::cards("多卡笔记", &store.snapshot().nodes[&note].body);
        assert_eq!(latest_cards.iter().map(|c| c.key.as_str()).collect::<Vec<_>>(), vec![perm1.as_str(), perm2.as_str()]);
    }
}
