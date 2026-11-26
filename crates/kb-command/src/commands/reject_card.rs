//! reject_card：不要 AI 出的卡——删掉这篇笔记（design/recall.md「AI 出的卡」）。它是 AI 专为这张卡写的，留着只会进收集盒占地方；
//! 白板上若有实例一起去掉（`notes::remove`，和 delete 同一套）。只有用户本人能用，撤销就回来。

use std::collections::BTreeSet;

use serde_json::{json, Value};

use crate::{command::*, notes::remove};

use super::accept_card::{suggested, Args};

pub struct RejectCard;

impl Command for RejectCard {
    fn name(&self) -> &'static str {
        "reject_card"
    }

    fn traits(&self) -> Traits {
        Traits { user_only: true, ..Traits::default() }
    }

    fn schema(&self) -> Value {
        obj("不要一张 AI 出的待收闪卡：删掉它。", &[("node", id("待收卡的 id 或问题"))], &["node"])
    }

    fn plan(&self, cx: &Cx, args: Value) -> Result<Plan, String> {
        let a: Args = parse_args(args)?;
        let id = suggested(cx, &a.node)?;
        Ok(Plan::write(remove(cx.snap, &BTreeSet::from([id])), json!({ "node": id })))
    }
}
