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

    fn schema(&self) -> Value {
        json!({ "query": "string", "limit": "number? (10)", "mode": "\"hybrid\" | \"text\" ? (hybrid：全文 + 语义；text：只用全文)" })
    }

    fn plan(&self, cx: &Cx, args: Value) -> Result<Plan, String> {
        let a: Args = parse_args(args)?;
        let hits = cx.store.retrieve(&a.query, a.limit, a.mode).map_err(|e| e.to_string())?;
        let hits: Vec<_> = hits
            .iter()
            .filter_map(|h| cx.snap.nodes.get(&h.id).map(|n| json!({ "id": n.id, "title": n.title, "snippet": h.snippet, "related": h.related })))
            .collect();
        Ok(Plan::read(json!({ "hits": hits })))
    }
}
