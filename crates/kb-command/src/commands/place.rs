//! 命令 place：把一张卡放到白板某个区域的某个位置（区域不存在就新建），返回实例 id。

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
        obj("把一张卡放到白板某个区域的某个位置（区域不存在会新建）。返回实例 id。", &[("node", string("卡片 id 或标题")), ("region", string("区域 id 或名字，默认 main；不存在会新建")), ("pos", pair("中心位置 [x, y]")), ("size", pair("尺寸 [w, h]，可省略"))], &["node", "pos"])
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
