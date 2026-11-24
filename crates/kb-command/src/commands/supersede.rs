//! supersede：新卡和旧卡矛盾、或明显取代了旧卡时，旧卡标 `status: superseded` + `superseded_by`（design/organize.md 过时）。
//! 不删、不改正文，白板上淡化（主题 `[status.superseded]`）。可撤销；整理会话里只记成"待确认"。

use kb_domain::{Change, Status};
use serde::Deserialize;
use serde_json::{json, Value};

use crate::{command::*, notes::*};

pub struct Supersede;

#[derive(Deserialize)]
struct Args {
    old: String,
    new: String,
}

impl Command for Supersede {
    fn name(&self) -> &'static str {
        "supersede"
    }

    fn schema(&self) -> Value {
        obj("新卡和旧卡矛盾或明显取代了旧卡时，把旧卡标成 superseded（不删，白板上淡化，可撤销）。", &[("old", string("被取代的旧卡 id 或标题")), ("new", string("取代它的新卡 id 或标题"))], &["old", "new"])
    }

    fn plan(&self, cx: &Cx, args: Value) -> Result<Plan, String> {
        let a: Args = parse_args(args)?;
        let (old, new) = (node_id(cx.snap, &a.old)?, node_id(cx.snap, &a.new)?);
        if old == new || cx.snap.nodes[&old].status.retired() || cx.snap.nodes[&new].status.retired() {
            return Err("要两张不同的、没被合并或取代的卡".into());
        }
        let before = note_of(cx.snap, old);
        let mut after = before.clone();
        after.node.status = Status::Superseded { by: new };
        let summary = format!("「{}」被「{}」取代", before.node.title, cx.snap.nodes[&new].title);
        Ok(Plan::write(vec![Change::Note { before: Some(before), after: Some(after) }], json!({ "old": old, "new": new, "summary": summary })))
    }
}
