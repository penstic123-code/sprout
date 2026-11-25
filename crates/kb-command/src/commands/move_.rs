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
    /// 换到哪个框（框的实例 id）；`root` = 根空间；不写 = 不换。pos 是新空间的局部坐标。
    parent: Option<String>,
}

impl Command for Move {
    fn name(&self) -> &'static str {
        "move"
    }

    fn schema(&self) -> Value {
        obj(
            "移动白板上的一个实例；带 parent 就是拖进或拖出框（包含关系跟着变）。",
            &[("instance", string("实例 id")), ("pos", pair("中心位置 [x, y]，是所在空间的局部坐标")), ("parent", string("换到哪个框（框的实例 id）；root 是根空间；不写不换"))],
            &["instance", "pos"],
        )
    }

    fn plan(&self, cx: &Cx, args: Value) -> Result<Plan, String> {
        let a: Args = parse_args(args)?;
        let before = cx.snap.instances.iter().find(|i| i.id == a.instance).ok_or("找不到实例")?;
        let mut after = Instance { pos: a.pos, ..before.clone() };
        match a.parent.as_deref() {
            None => {}
            Some("root") => after.parent = None,
            Some(p) => {
                let frame = p.parse::<Id>().ok().and_then(|p| cx.snap.instances.iter().find(|i| i.id == p)).ok_or("找不到这个框")?;
                (after.parent, after.region) = (Some(frame.id), frame.region);
            }
        }
        Ok(Plan::write(vec![Change::Instance { before: Some(before.clone()), after: Some(after) }], json!({ "instance": a.instance })))
    }
}
