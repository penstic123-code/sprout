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
        let last = cx.store.last_reviews().map_err(|e| e.to_string())?.into_iter().find(|r| r.node == node && r.card == key);
        let r = recall::schedule(&cx.settings.recall.fsrs, last.as_ref(), new_id(), node, key.clone(), a.grade, now());
        let out = json!({ "node": node, "card": key, "due": r.due, "stability": r.stability });
        if let Some(p) = a.progress {
            let state = recall::progress_state(&r, cx.settings.recall.verified_days);
            let note = format!("复习「{}」自评 {}", cx.snap.nodes[&node].title, json!(a.grade).as_str().unwrap_or_default());
            let args = json!({ "component": p, "state": state.key(), "evidence_kind": "self_report", "evidence": note });
            changes.extend(UpdateProgress.plan(cx, args)?.changes);
        }
        changes.push(Change::Review { before: None, after: Some(r) });
        Ok(Plan::write(changes, out))
    }
}
