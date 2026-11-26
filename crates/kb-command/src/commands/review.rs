//! review：记一次闪卡自评，按 FSRS 排下次复习（roadmap P12，design/recall.md）。
//! 只有闪卡（`flashcard: true`）能评，三档。公式在 kb-domain recall.rs；这里只取上一次的状态、组装 Change。给了 progress 就在同一次操作里写回学习进度（复用 update_progress），一次撤销两样都回去。

use kb_domain::{
    deck::Mark,
    recall::{self, Grade},
    Change,
};
use serde::Deserialize;
use serde_json::{json, Value};

use crate::{clock::now, command::*, flashcards::card_id, ids::new_id};

use super::update_progress::UpdateProgress;

pub struct Review;

#[derive(Deserialize)]
struct Args {
    node: String,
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
                ("node", id("卡片 id 或标题")),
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
        let last = cx.store.last_reviews().map_err(|e| e.to_string())?.into_iter().find(|r| r.node == node);
        let r = recall::schedule(&cx.settings.recall.fsrs, last.as_ref(), new_id(), node, a.grade, now());
        let out = json!({ "node": node, "due": r.due, "stability": r.stability });
        let mut changes = Vec::new();
        if let Some(p) = a.progress {
            let state = recall::progress_state(&r, cx.settings.recall.verified_days);
            let note = format!("复习「{}」自评 {}", cx.snap.nodes[&node].title, json!(a.grade).as_str().unwrap_or_default());
            let args = json!({ "component": p, "state": state.key(), "evidence_kind": "self_report", "evidence": note });
            changes = UpdateProgress.plan(cx, args)?.changes;
        }
        changes.push(Change::Review { before: None, after: Some(r) });
        Ok(Plan::write(changes, out))
    }
}
