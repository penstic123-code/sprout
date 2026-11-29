//! list：按状态列出卡片（每日整理用它找草稿）。只读；每张卡带上它放在哪些白板上，方便决定还要不要 place。

use kb_domain::Status;
use serde::Deserialize;
use serde_json::{json, Value};

use crate::command::*;

pub struct List;

#[derive(Deserialize)]
struct Args {
    status: Option<Status>,
    #[serde(default = "hundred")]
    limit: usize,
}

fn hundred() -> usize {
    100
}

impl Command for List {
    fn name(&self) -> &'static str {
        "list"
    }

    fn schema(&self) -> Value {
        obj("按状态列出卡片（id、标题、状态、放在哪些白板上）；不写 status 就列全部还在的卡（已并进别的卡、扔掉的不列）。", &[("status", one_of("只列这个状态的卡", &["draft", "confirmed"])), ("limit", integer("最多返回几张，默认 100"))], &[])
    }

    fn plan(&self, cx: &Cx, args: Value) -> Result<Plan, String> {
        let a: Args = parse_args(args)?;
        let s = cx.snap;
        // 按 id（= 新建顺序）排：`limit` 截掉的总是同一批，结果也每次排得一样。
        let mut all: Vec<_> = s.nodes.values().filter(|n| a.status.map_or(!n.status.gone(), |st| n.status == st)).collect();
        all.sort_by_key(|n| n.id);
        let nodes: Vec<_> = all
            .iter()
            .take(a.limit)
            .map(|n| {
                let boards: Vec<_> = s.instances.iter().filter(|i| i.node == n.id).filter_map(|i| s.regions.get(&i.region)).map(|r| r.name.clone()).collect();
                // 键总在，没有要点就是空串（空的不渲染，行的键一致才排成表）。
                let gist = cx.store.gist(n.id, n.text_hash()).ok().flatten().unwrap_or_default();
                json!({ "id": n.id, "title": n.title, "status": n.status.word(), "gist": gist, "boards": boards })
            })
            .collect();
        Ok(Plan::read(json!({ "nodes": nodes, "total": all.len() })))
    }
}
