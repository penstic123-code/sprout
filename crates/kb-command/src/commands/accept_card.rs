//! accept_card：收下 AI 出的卡——`flashcard: suggested` 改成 `true`，别的不动（design/recall.md「AI 出的卡」）。只有用户本人能用。

use kb_domain::{
    deck::{self, Mark},
    prop,
};
use serde::Deserialize;
use serde_json::{json, Value};

use crate::{command::*, flashcards::*};

pub struct AcceptCard;

#[derive(Deserialize)]
pub(super) struct Args {
    pub(super) node: String,
}

/// 参数里的待收卡（accept_card、reject_card 共用）。
pub(super) fn suggested(cx: &Cx, s: &str) -> Result<kb_domain::Id, String> {
    match card_id(cx.snap, s)? {
        (id, Mark::Suggested) => Ok(id),
        _ => Err(format!("这张不是待收的卡：{s}")),
    }
}

impl Command for AcceptCard {
    fn name(&self) -> &'static str {
        "accept_card"
    }

    fn traits(&self) -> Traits {
        Traits { user_only: true, ..Traits::default() }
    }

    fn schema(&self) -> Value {
        obj("收下一张 AI 出的待收闪卡。", &[("node", id("待收卡的 id 或问题"))], &["node"])
    }

    fn plan(&self, cx: &Cx, args: Value) -> Result<Plan, String> {
        let a: Args = parse_args(args)?;
        let id = suggested(cx, &a.node)?;
        let mut changes = Vec::new();
        edit_props(cx.snap, &mut changes, id, |p| prop::set(p, deck::MARK, Some(Mark::Card.raw())));
        Ok(Plan::write(changes, json!({ "node": id })))
    }
}
