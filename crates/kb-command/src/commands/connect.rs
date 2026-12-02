//! 命令 connect：在两张卡之间连一条关系，或删掉一条（child = 包含，其余是语义关系）。

use std::collections::{HashMap, HashSet};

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
    /// 不写就用设置里 `relations.default_type`（用户随手连线）。
    r#type: Option<String>,
    /// 线上的说明；碰到已有的边就改它的说明。空字符串 = 清掉说明；不写 = 不动。
    note: Option<String>,
    /// true = 删掉这条关系（视图里拖卡换父：连新的 child、断开旧的一条）。
    #[serde(default)]
    remove: bool,
}

/// 包含必须是 DAG：从 `start` 沿包含边能走到 `goal` 就是环。邻接表只建一次，不用每访问一个节点就扫全部关系。
pub fn reaches(snap: &Snapshot, start: Id, goal: Id) -> bool {
    reaches_over(snap.relations.iter(), start, goal)
}

/// `reaches` 的底：边由调用方给（可以是"快照的边 + 本次改动"，不必克隆快照）。
pub fn reaches_over<'a>(edges: impl Iterator<Item = &'a Relation>, start: Id, goal: Id) -> bool {
    let mut kids: HashMap<Id, Vec<Id>> = HashMap::new();
    for r in edges.filter(|r| r.kind == RelationKind::Contains && r.status != RelationStatus::Rejected) {
        kids.entry(r.from).or_default().push(r.to);
    }
    let mut seen = HashSet::from([start]);
    let mut todo = vec![start];
    while let Some(at) = todo.pop() {
        if at == goal {
            return true;
        }
        for &k in kids.get(&at).into_iter().flatten() {
            if seen.insert(k) {
                todo.push(k);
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
        obj("在两张卡之间连一条关系，remove 为 true 时删掉这一条。type 写 child 表示包含，其他名字是语义关系，不写用默认类型。note 是线上的说明，已有的边会改它的说明；note 写空字符串 \"\" 清掉说明。", &[("from", id("起点卡片 id 或标题")), ("to", id("终点卡片 id 或标题")), ("type", string("child（包含）或关系名，如 supports、contradicts；可不写")), ("note", string("线上的说明，可不写；空字符串清掉说明")), ("remove", json!({ "type": "boolean", "description": "true 表示删掉这条关系（type 同上），不是连" }))], &["from", "to"])
    }

    fn plan(&self, cx: &Cx, args: Value) -> Result<Plan, String> {
        let a: Args = parse_args(args)?;
        let (from, to) = (node_id(cx.snap, &a.from)?, node_id(cx.snap, &a.to)?);
        let ty = a.r#type.unwrap_or_else(|| cx.settings.relations.default_type.clone());
        if from == to {
            return Err("不能连到自己".into());
        }
        let kind = if ty == "child" {
            if a.note.is_some() {
                return Err("包含关系存不下说明，不要写 note".into());
            }
            if !a.remove && reaches(cx.snap, to, from) {
                return Err("包含关系不能成环".into());
            }
            RelationKind::Contains
        } else if is_word(&ty) {
            RelationKind::Semantic(ty)
        } else {
            return Err("关系类型只能是字母数字下划线".into());
        };
        let before = note_of(cx.snap, from);
        let mut after = before.clone();
        if a.remove {
            if a.note.is_some() {
                return Err("删关系不要写 note".into());
            }
            after.relations.retain(|r| !r.same_edge(from, to, &kind));
            if after.relations.len() == before.relations.len() {
                return Err("没有这条关系".into());
            }
            let mut changes = vec![Change::Note { before: Some(before), after: Some(after) }];
            if let Some(b) = cx.snap.bends.get(&kb_domain::Bend::id_of(from, to, &kind)) {
                changes.push(Change::Bend { before: Some(b.clone()), after: None });
            }
            return Ok(Plan::write(changes, json!({ "from": from, "to": to, "removed": true })));
        }
        // 用户明确要这条边：已有的建议或拒绝记录直接转成已确认（来源留着），不另加一条。
        // 说明：没写 = 不动，写了空串或纯空白 = 清掉，其余 = 换成它。
        let note = a.note.map(|n| Some(n.trim().to_string()).filter(|n| !n.is_empty()));
        match after.relations.iter_mut().find(|r| r.same_edge(from, to, &kind)) {
            // 已确认的边：只有说明变了才算一次修改（改说明）。
            Some(r) if r.status == RelationStatus::Confirmed && note.as_ref().is_none_or(|n| *n == r.note) => return Err("这条关系已经有了".into()),
            Some(r) => {
                r.status = RelationStatus::Confirmed;
                if let Some(n) = note {
                    r.note = n;
                }
            }
            None => after = with_relation(after, Relation { note: note.flatten(), ..Relation::new(from, to, kind) }),
        }
        Ok(Plan::write(vec![Change::Note { before: Some(before), after: Some(after) }], json!({ "from": from, "to": to })))
    }
}
