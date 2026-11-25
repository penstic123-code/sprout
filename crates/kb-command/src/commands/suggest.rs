//! suggest：提议一条语义关系，写成 `status: suggested`，带来源（谁、模型、把握、证据、正文版本）。
//! 规则（design/organize.md 自动连接）：每张卡同时挂着的建议最多 `relations.suggest_cap` 条，满了只在新的更有把握时
//! 替换最弱的那条；被拒绝的边在来源笔记正文没变时不再提。建议存在来源笔记里，所以"每张卡"按来源笔记数。

use kb_domain::{body_version, Change, Relation, RelationKind, RelationStatus, Source};
use serde::Deserialize;
use serde_json::{json, Value};

use crate::{command::*, commands::create::is_word, notes::*};

pub struct Suggest;

#[derive(Deserialize)]
struct Args {
    from: String,
    to: String,
    r#type: String,
    /// 不填当作一半把握。
    confidence: Option<f32>,
    #[serde(default)]
    evidence: String,
}

impl Command for Suggest {
    fn name(&self) -> &'static str {
        "suggest"
    }

    fn schema(&self) -> Value {
        obj(
            "提议两张卡之间有一条关系（等用户确认，不是定论）。type 是关系名，如 supports、example_of。",
            &[
                ("from", string("起点卡片 id 或标题")),
                ("to", string("终点卡片 id 或标题")),
                ("type", string("关系名")),
                ("confidence", number("把握，0 到 1")),
                ("evidence", string("支持这条关系的原文片段，一两句")),
            ],
            &["from", "to", "type"],
        )
    }

    fn plan(&self, cx: &Cx, args: Value) -> Result<Plan, String> {
        let a: Args = parse_args(args)?;
        if a.r#type == "child" {
            return Err("包含关系不用提议，直接 connect".into());
        }
        if !is_word(&a.r#type) {
            return Err("关系类型只能是字母数字下划线".into());
        }
        let (from, to) = (node_id(cx.snap, &a.from)?, node_id(cx.snap, &a.to)?);
        if from == to {
            return Err("不能连到自己".into());
        }
        let kind = RelationKind::Semantic(a.r#type);
        let before = note_of(cx.snap, from);
        let version = body_version(&before.node.body);
        let mut after = before.clone();
        if let Some(i) = after.relations.iter().position(|r| r.same_edge(from, to, &kind)) {
            let old = &after.relations[i];
            match old.status {
                RelationStatus::Confirmed => return Err("这条关系已经确认过了".into()),
                RelationStatus::Suggested => return Err("这条关系已经提议过了".into()),
                RelationStatus::Rejected if old.source.as_ref().is_some_and(|s| s.version == version) => {
                    return Err("用户拒绝过这条关系，卡片正文没变，不再提议".into());
                }
                RelationStatus::Rejected => _ = after.relations.remove(i),
            }
        }
        let confidence = a.confidence.unwrap_or(0.5).clamp(0.0, 1.0);
        let pending = after.relations.iter().enumerate().filter(|(_, r)| r.status == RelationStatus::Suggested);
        let weakest = pending.clone().min_by(|x, y| x.1.confidence().total_cmp(&y.1.confidence())).map(|(i, r)| (i, r.confidence()));
        let mut replaced = None;
        if pending.count() >= cx.settings.relations.suggest_cap {
            match weakest {
                Some((i, c)) if confidence > c => replaced = Some(after.relations.remove(i).to),
                _ => return Err(format!("这张卡已经挂着 {} 条更有把握的建议", cx.settings.relations.suggest_cap)),
            }
        }
        let source = Source { by: cx.ctx.actor, model: cx.ctx.model.clone(), confidence, evidence: a.evidence, version };
        let r = Relation { status: RelationStatus::Suggested, source: Some(source), ..Relation::new(from, to, kind) };
        let after = with_relation(after, r);
        Ok(Plan::write(vec![Change::Note { before: Some(before), after: Some(after) }], json!({ "from": from, "to": to, "status": "suggested", "replaced": replaced })))
    }
}
