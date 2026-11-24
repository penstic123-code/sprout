use kb_domain::{Change, Instance, Region};
use serde::Deserialize;
use serde_json::{json, Value};

use crate::{command::*, ids::new_id, notes::node_id};

pub struct Place;

#[derive(Deserialize)]
struct Args {
    node: String,
    #[serde(default = "main")]
    region: String,
    pos: [f64; 2],
    size: Option<[f64; 2]>,
}

fn main() -> String {
    "main".into()
}

impl Command for Place {
    fn name(&self) -> &'static str {
        "place"
    }

    fn schema(&self) -> Value {
        json!({ "node": "id or title", "region": "id or name? (main; created if missing)", "pos": "[x, y] center", "size": "[w, h]?" })
    }

    fn plan(&self, cx: &Cx, args: Value) -> Result<Plan, String> {
        let a: Args = parse_args(args)?;
        let node = node_id(cx.snap, &a.node)?;
        let mut changes = Vec::new();
        let found = cx.snap.regions.values().find(|r| r.name == a.region || r.id.to_string() == a.region);
        let region = match found {
            Some(r) => r.id,
            None => {
                let r = Region { id: new_id(), name: a.region, bounds: [0.0, 0.0, 4000.0, 3000.0], style: None };
                changes.push(Change::Region { before: None, after: Some(r.clone()) });
                r.id
            }
        };
        let id = new_id();
        changes.push(Change::Instance { before: None, after: Some(Instance { id, node, region, parent: None, pos: a.pos, size: a.size, style: None }) });
        Ok(Plan::write(changes, json!({ "instance": id, "region": region })))
    }
}
