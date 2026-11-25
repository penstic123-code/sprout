//! 命令 connect：在两张卡之间连一条关系（child = 包含，其余是语义关系）。

use kb_domain::{Change, Id, Relation, RelationKind, RelationStatus, Snapshot};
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
pub fn reaches(snap: &Snapshot, start: Id, goal: Id) -> bool {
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
        let mut after = before.clone();
        // 用户明确要这条边：已有的建议或拒绝记录直接转成已确认（来源留着），不另加一条。
        match after.relations.iter_mut().find(|r| r.same_edge(from, to, &kind)) {
            Some(r) if r.status == RelationStatus::Confirmed => return Err("这条关系已经有了".into()),
            Some(r) => r.status = RelationStatus::Confirmed,
            None => after = with_relation(after, Relation::new(from, to, kind)),
        }
        Ok(Plan::write(vec![Change::Note { before: Some(before), after: Some(after) }], json!({ "from": from, "to": to })))
    }
}
