//! 命令 reparent：把一张卡换到另一张卡下面（design/views.md「目标层级」）。目标树、规划页里拖卡挂到别的目标上就是它。
//! 断开旧父、挂上新父是一次操作、一次撤销（不让界面拼两条 connect：中间那一刻卡谁都不属于，撤销也要撤两下）。
//! 旧父默认是它现在的目标父级（写了 horizon 的直接父级）；主题、枢纽收它的那条不动——那不是目标层级。
//! 写了 `from` 就只断那一条（目标树以外的调用方知道自己从哪拖来）。白板上的位置由 nest.rs 照包含规则跟着挪。

use std::collections::BTreeMap;

use kb_domain::{Change, Id, Relation, RelationKind, RelationStatus};
use serde::Deserialize;
use serde_json::{json, Value};

use crate::{command::*, commands::connect::reaches, goals::Goals, notes::*, query::Containment};

pub struct Reparent;

#[derive(Deserialize)]
struct Args {
    node: String,
    to: String,
    from: Option<String>,
}

impl Command for Reparent {
    fn name(&self) -> &'static str {
        "reparent"
    }

    fn schema(&self) -> Value {
        obj("把一张卡换到另一张卡下面（包含关系）：断开旧父、挂到 to 下，一次操作。旧父默认是它现在所属的目标（写了 horizon 的直接父级），写了 from 就只断开 from 那一条。", &[("node", id("要挪的卡片 id 或标题")), ("to", id("新父卡片 id 或标题")), ("from", id("只断开这个旧父，可不写"))], &["node", "to"])
    }

    fn plan(&self, cx: &Cx, args: Value) -> Result<Plan, String> {
        let a: Args = parse_args(args)?;
        let (node, to) = (node_id(cx.snap, &a.node)?, node_id(cx.snap, &a.to)?);
        if node == to {
            return Err("不能挂到自己下面".into());
        }
        if cx.snap.nodes.get(&to).is_some_and(|n| n.status.retired()) {
            return Err("目标卡片已归档或合并，不能作为父级".into());
        }
        if reaches(cx.snap, node, to) {
            return Err("不能挂到自己下面的卡下面（包含关系不能成环）".into());
        }
        let tree = Containment::of(cx.snap);
        let old: Vec<Id> = match &a.from {
            Some(f) => {
                let f = node_id(cx.snap, f)?;
                if !tree.parents(node).contains(&f) {
                    return Err("from 不是它现在的父级".into());
                }
                vec![f]
            }
            None => {
                let horizon_key = cx.settings.view.field(None, "horizon");
                Goals { snap: cx.snap, tree: &tree, horizon_key, colors: &[] }.goal_parents(node).collect()
            }
        };
        // 每张父卡改一次：旧父去掉这条，新父加上这条（新父本来就是旧父之一时只是留着）。按 id 排好，改动的先后每次一样。
        let mut notes: BTreeMap<Id, kb_domain::Note> = BTreeMap::new();
        for p in old.iter().copied().filter(|&p| p != to) {
            let mut n = note_of(cx.snap, p);
            n.relations.retain(|r| !r.same_edge(p, node, &RelationKind::Contains));
            notes.insert(p, n);
        }
        if !tree.parents(node).contains(&to) {
            let mut n = note_of(cx.snap, to);
            // 已有一条建议中的包含（AI 提的）就转成已确认，不另加一条（同 connect）。
            let had = n.relations.iter_mut().find(|r| r.same_edge(to, node, &RelationKind::Contains)).map(|r| r.status = RelationStatus::Confirmed).is_some();
            if !had {
                n = with_relation(n, Relation::new(to, node, RelationKind::Contains));
            }
            notes.insert(to, n);
        }
        if notes.is_empty() {
            return Err("已经挂在它下面了".into());
        }
        let changes = notes.into_iter().map(|(id, after)| Change::Note { before: cx.snap.note(id), after: Some(after) }).collect();
        Ok(Plan::write(changes, json!({ "node": node, "to": to, "from": old })))
    }
}
