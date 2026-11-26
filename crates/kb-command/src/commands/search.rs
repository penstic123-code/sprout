//! 命令 search：搜索卡片（全文或混合检索），结果带状态，按相关度排。

use kb_domain::SearchMode;
use serde::Deserialize;
use serde_json::{json, Value};

use crate::command::*;

pub struct Search;

#[derive(Deserialize)]
struct Args {
    query: String,
    #[serde(default = "ten")]
    limit: usize,
    #[serde(default)]
    mode: SearchMode,
}

fn ten() -> usize {
    10
}

impl Command for Search {
    fn name(&self) -> &'static str {
        "search"
    }

    fn traits(&self) -> Traits {
        Traits { reads_store: true, ..Traits::default() }
    }

    fn schema(&self) -> Value {
        obj("全文搜索卡片（含附件取出的文字），每条带 kind、所在白板名 region（没摆的没有），返回相关度从高到低的结果；命中在附件里时带 file 和 page（从 0 数），可用 read 的 file 和 pages 读那一页。", &[("query", string("搜索词")), ("limit", integer("最多返回几条，默认 10")), ("mode", one_of("hybrid（默认）：全文 + 语义；text：只用全文", &["hybrid", "text"]))], &["query"])
    }

    fn plan(&self, cx: &Cx, args: Value) -> Result<Plan, String> {
        let a: Args = parse_args(args)?;
        let hits = cx.store.retrieve(&a.query, a.limit, a.mode).map_err(|e| e.to_string())?;
        let hits: Vec<_> = hits
            .iter()
            .filter_map(|h| {
                let n = cx.snap.nodes.get(&h.id)?;
                // 有要点就给要点，没有（新卡、刚改过）才给命中处的片段（design/tokens.md 第 6 节）。两个键总在、另一个留空：空的不渲染，行的键一致才排成表。
                let gist = cx.store.gist(n.id, n.text_hash()).ok().flatten().unwrap_or_default();
                let snippet = if gist.is_empty() { h.snippet.as_str() } else { "" };
                let mut hit = json!({ "id": n.id, "title": n.title, "kind": n.kind, "status": n.status.word(), "gist": gist, "snippet": snippet, "related": h.related });
                // 卡摆在哪块白板：第一个实例所在区域的名字；没摆（收集盒里的）不写
                if let Some(r) = cx.snap.instances.iter().find(|i| i.node == n.id).and_then(|i| cx.snap.regions.get(&i.region)) {
                    hit["region"] = r.name.clone().into();
                    hit["region_id"] = r.id.to_string().into();
                }
                // 命中在附件文字里才有文件和页（从 0 数）；正文命中不写这两项。一张卡几个附件时页码会撞，所以总带着文件
                if let Some(at) = &h.page {
                    hit["file"] = at.file.clone().into();
                    hit["page"] = at.page.into();
                }
                Some(hit)
            })
            .collect();
        Ok(Plan::read(json!({ "hits": hits })))
    }
}
