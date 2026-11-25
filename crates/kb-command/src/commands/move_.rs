//! 命令 move：移动白板上的一个实例（拖动松手、整理布局都走它）。

use kb_domain::{Change, Id, Instance};
use serde::Deserialize;
use serde_json::{json, Value};

use crate::command::*;

pub struct Move;

#[derive(Deserialize)]
struct Args {
    instance: Id,
    pos: [f64; 2],
}

impl Command for Move {
    fn name(&self) -> &'static str {
        "move"
    }

    fn schema(&self) -> Value {
        obj("移动白板上的一个实例。", &[("instance", string("实例 id")), ("pos", pair("中心位置 [x, y]"))], &["instance", "pos"])
    }

    fn plan(&self, cx: &Cx, args: Value) -> Result<Plan, String> {
        let a: Args = parse_args(args)?;
        let before = cx.snap.instances.iter().find(|i| i.id == a.instance).ok_or("找不到实例")?;
        let after = Instance { pos: a.pos, ..before.clone() };
        Ok(Plan::write(vec![Change::Instance { before: Some(before.clone()), after: Some(after) }], json!({ "instance": a.instance })))
    }
}
