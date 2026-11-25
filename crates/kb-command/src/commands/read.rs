//! 命令 read：读一张卡的完整内容和它的关系（只读）。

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
        obj("读一张卡的完整内容、属性和它的关系。", &[("node", string("卡片 id 或标题"))], &["node"])
    }

    fn plan(&self, cx: &Cx, args: Value) -> Result<Plan, String> {
        let a: Args = parse_args(args)?;
        let id = node_id(cx.snap, &a.node)?;
        let s = cx.snap;
        let out: Vec<_> = s.relations.iter().filter(|r| r.from == id).collect();
        let into: Vec<_> = s.relations.iter().filter(|r| r.to == id).collect();
        let instances: Vec<_> = s.instances.iter().filter(|i| i.node == id).collect();
        Ok(Plan::read(json!({ "node": s.nodes[&id], "props": crate::props::of(s, id), "relations": out, "backlinks": into, "instances": instances })))
    }
}
