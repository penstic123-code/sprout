use std::collections::BTreeSet;

use kb_domain::{link, Change, RelationKind, Status};
use serde::Deserialize;
use serde_json::{json, Value};

use crate::{command::*, commands::create::is_word, notes::*};

pub struct Patch;

#[derive(Deserialize)]
struct Args {
    node: String,
    title: Option<String>,
    body: Option<String>,
    kind: Option<String>,
    status: Option<Status>,
}

impl Command for Patch {
    fn name(&self) -> &'static str {
        "patch"
    }

    fn schema(&self) -> Value {
        json!({ "node": "id or title", "title": "string?", "body": "string?", "kind": "string?", "status": "draft|confirmed?" })
    }

    fn plan(&self, cx: &Cx, args: Value) -> Result<Plan, String> {
        let a: Args = parse_args(args)?;
        let id = node_id(cx.snap, &a.node)?;
        let before = note_of(cx.snap, id);
        let mut after = before.clone();
        let n = &mut after.node;
        if let Some(t) = a.title.filter(|t| !t.trim().is_empty()) {
            n.title = t;
        }
        if let Some(b) = a.body {
            n.body = b;
        }
        if let Some(k) = a.kind {
            if !is_word(&k) {
                return Err("类型只能是字母数字下划线".into());
            }
            n.kind = k;
        }
        if let Some(s) = a.status {
            n.status = s;
        }
        // 改标题：所有指向旧标题的双链一起改，合成同一次操作（plan.md 3.2）。
        let (old, new) = (before.node.title.clone(), n.title.clone());
        let mut changes = Vec::new();
        if new != old {
            n.body = link::rename(&n.body, &old, &new).unwrap_or(n.body.clone());
            let linkers: BTreeSet<_> =
                cx.snap.relations.iter().filter(|r| r.to == id && r.from != id && r.kind == RelationKind::Reference).map(|r| r.from).collect();
            for f in linkers {
                let b = note_of(cx.snap, f);
                if let Some(body) = link::rename(&b.node.body, &old, &new) {
                    let mut a = b.clone();
                    a.node.body = body;
                    changes.push(Change::Note { before: Some(b), after: Some(a) });
                }
            }
        }
        if after != before {
            changes.insert(0, Change::Note { before: Some(before), after: Some(after) });
        }
        if changes.is_empty() {
            return Err("没有要改的内容".into());
        }
        Ok(Plan::write(changes, json!({ "id": id })))
    }
}
