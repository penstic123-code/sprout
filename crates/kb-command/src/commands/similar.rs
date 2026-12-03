//! 命令 similar：给一张卡找可能相似的卡（只读）。本地向量近邻在前（带余弦分数），再补卡的标题（没标题取正文第一行）的全文命中（没有分数）。
//! 不含它自己，也不含合并、被取代、在废纸篓里的卡；每条带 `linked`：两张卡之间已有任何关系（含待确认、被拒绝的，好让 AI 别重复提）。
//! 向量没准备好时只有全文那部分。要不要连、连成什么，由 AI 问用户后用 `connect` 决定，这里不写任何东西。

use std::collections::HashSet;

use kb_domain::Id;
use serde::Deserialize;
use serde_json::{json, Value};

use crate::{command::*, notes::node_id};

pub struct Similar;

#[derive(Deserialize)]
struct Args {
    card: String,
    k: Option<usize>,
}

impl Command for Similar {
    fn name(&self) -> &'static str {
        "similar"
    }

    fn traits(&self) -> Traits {
        Traits { reads_store: true, ..Traits::default() }
    }

    fn schema(&self) -> Value {
        obj(
            "找和一张卡可能相似的卡（本地向量近邻 + 标题全文命中），返回 id、标题、score（向量相似度，只有全文命中的没有）、linked（两张卡之间已有关系）。只读：要连线另用 connect。",
            &[("card", id("要找相似卡的那张卡的 id 或标题")), ("k", integer("最多返回几条，默认见设置"))],
            &["card"],
        )
    }

    fn plan(&self, cx: &Cx, args: Value) -> Result<Plan, String> {
        let a: Args = parse_args(args)?;
        let me = node_id(cx.snap, &a.card)?;
        let k = a.k.unwrap_or(cx.settings.similar.k);
        let live = |o: &Id| cx.snap.nodes.get(o).is_some_and(|n| !n.status.retired());
        let near = cx.store.similar(me, k * 2).map_err(|e| e.to_string())?;
        let vectors = !near.is_empty();
        let text = cx.store.search(cx.snap.nodes[&me].gist(), k * 2).map_err(|e| e.to_string())?;
        let mut seen = HashSet::from([me]);
        let picks = near.into_iter().map(|(o, s)| (o, Some(s))).chain(text.into_iter().map(|o| (o, None)));
        let similar: Vec<Value> = picks
            .filter(|(o, _)| seen.insert(*o) && live(o))
            .take(k)
            .map(|(o, score)| {
                let linked = cx.snap.relations.iter().any(|r| (r.from, r.to) == (me, o) || (r.from, r.to) == (o, me));
                json!({ "id": o, "title": cx.snap.nodes[&o].gist(), "score": score, "linked": linked })
            })
            .collect();
        Ok(Plan::read(json!({ "similar": similar, "vectors": vectors })))
    }
}
