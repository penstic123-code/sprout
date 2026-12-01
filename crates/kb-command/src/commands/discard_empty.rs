//! 命令 discard_empty：新卡结束编辑时还是空的就删掉（"空新卡"规则）；不空什么也不做。删的就是 `delete` 那一步，所以撤销、日志照常。
//! 空 = 标题、正文都空（附件是正文里的一行，正文空就没有），编辑页上、白板上它的卡上都没有笔迹；笔记不在了不算空。

use kb_domain::{Id, Snapshot};
use serde::Deserialize;
use serde_json::{json, Value};

use super::batch::{run_steps, step};
use crate::command::*;

pub struct DiscardEmpty;

#[derive(Deserialize)]
struct Args {
    node: Id,
}

/// 新卡还是空的。
fn is_empty(snap: &Snapshot, node: Id) -> bool {
    let Some(n) = snap.nodes.get(&node) else { return false };
    let mine: Vec<Id> = snap.instances.iter().filter(|i| i.node == node).map(|i| i.id).collect();
    let inked = |s: &kb_domain::Stroke| s.page.as_ref().is_some_and(|p| p.note == node) || s.members.iter().any(|m| mine.contains(m));
    n.title.trim().is_empty() && n.body.trim().is_empty() && !snap.strokes.values().any(inked)
}

impl Command for DiscardEmpty {
    fn name(&self) -> &'static str {
        "discard_empty"
    }

    fn traits(&self) -> Traits {
        Traits { compound: true, ..Traits::default() }
    }

    fn schema(&self) -> Value {
        obj("这张卡还是空的（没标题、没正文、没笔迹）就删掉，否则什么也不做。", &[("node", id("卡片 id"))], &["node"])
    }

    fn plan(&self, cx: &Cx, args: Value) -> Result<Plan, String> {
        let a: Args = parse_args(args)?;
        if is_empty(cx.snap, a.node) { run_steps(cx, vec![step("delete", json!({ "nodes": [a.node] }))]) } else { Ok(Plan::read(json!({ "results": [] }))) }
    }
}
