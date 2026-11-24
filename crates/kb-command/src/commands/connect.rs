use kb_domain::{Change, Id, Relation, RelationKind, Snapshot};
use serde::Deserialize;
use serde_json::{json, Value};

use crate::{command::*, commands::create::is_word, notes::*};

pub struct Connect;

#[derive(Deserialize)]
struct Args {
    from: String,
    to: String,
    /// `child` = 包含；其他名字 = 语义关系的类型（supports、contradicts……）。
    r#type: String,
}

/// 包含必须是 DAG：从 `start` 沿包含边能走到 `goal` 就是环。
fn reaches(snap: &Snapshot, start: Id, goal: Id) -> bool {
    let mut seen = vec![start];
    let mut i = 0;
    while let Some(&at) = seen.get(i) {
        i += 1;
        if at == goal {
            return true;
        }
        for r in snap.relations.iter().filter(|r| r.from == at && r.kind == RelationKind::Contains) {
            if !seen.contains(&r.to) {
                seen.push(r.to);
            }
        }
    }
    false
}

impl Command for Connect {
    fn name(&self) -> &'static str {
        "connect"
    }

    fn schema(&self) -> Value {
        obj("在两张卡之间连一条关系。type 写 child 表示包含，其他名字是语义关系。", &[("from", string("起点卡片 id 或标题")), ("to", string("终点卡片 id 或标题")), ("type", string("child（包含）或关系名，如 supports、contradicts"))], &["from", "to", "type"])
    }

    fn plan(&self, cx: &Cx, args: Value) -> Result<Plan, String> {
        let a: Args = parse_args(args)?;
        let (from, to) = (node_id(cx.snap, &a.from)?, node_id(cx.snap, &a.to)?);
        let kind = if a.r#type == "child" {
            if reaches(cx.snap, to, from) {
                return Err("包含关系不能成环".into());
            }
            RelationKind::Contains
        } else if is_word(&a.r#type) {
            RelationKind::Semantic(a.r#type)
        } else {
            return Err("关系类型只能是字母数字下划线".into());
        };
        let before = note_of(cx.snap, from);
        let r = Relation { from, to, kind };
        if before.relations.contains(&r) {
            return Err("这条关系已经有了".into());
        }
        let after = with_relation(before.clone(), r);
        Ok(Plan::write(vec![Change::Note { before: Some(before), after: Some(after) }], json!({ "from": from, "to": to })))
    }
}
