use serde::Deserialize;
use serde_json::{json, Value};

use crate::command::*;

pub struct Search;

#[derive(Deserialize)]
struct Args {
    query: String,
    #[serde(default = "ten")]
    limit: usize,
}

fn ten() -> usize {
    10
}

impl Command for Search {
    fn name(&self) -> &'static str {
        "search"
    }

    fn schema(&self) -> Value {
        json!({ "query": "string", "limit": "number? (10)" })
    }

    fn plan(&self, cx: &Cx, args: Value) -> Result<Plan, String> {
        let a: Args = parse_args(args)?;
        let ids = cx.store.search(&a.query, a.limit).map_err(|e| e.to_string())?;
        let hits: Vec<_> = ids.iter().filter_map(|id| cx.snap.nodes.get(id)).map(|n| json!({ "id": n.id, "title": n.title })).collect();
        Ok(Plan::read(json!({ "hits": hits })))
    }
}
