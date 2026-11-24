use serde::Deserialize;
use serde_json::{json, Value};

use crate::{command::*, notes::node_id};

pub struct Read;

#[derive(Deserialize)]
struct Args {
    node: String,
}

impl Command for Read {
    fn name(&self) -> &'static str {
        "read"
    }

    fn schema(&self) -> Value {
        json!({ "node": "id or title" })
    }

    fn plan(&self, cx: &Cx, args: Value) -> Result<Plan, String> {
        let a: Args = parse_args(args)?;
        let id = node_id(cx.snap, &a.node)?;
        let s = cx.snap;
        let out: Vec<_> = s.relations.iter().filter(|r| r.from == id).collect();
        let into: Vec<_> = s.relations.iter().filter(|r| r.to == id).collect();
        let instances: Vec<_> = s.instances.iter().filter(|i| i.node == id).collect();
        Ok(Plan::read(json!({ "node": s.nodes[&id], "relations": out, "backlinks": into, "instances": instances })))
    }
}
