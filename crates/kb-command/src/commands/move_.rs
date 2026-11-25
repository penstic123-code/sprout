//! 命令 move：移动白板上的一个实例（拖动松手、整理布局都走它）。

use kb_domain::{Change, Id, Instance, Snapshot};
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
        if let Some(p) = a.parent.as_deref() {
            let f = frame(cx.snap, p, Some(a.instance))?;
            after.parent = f.map(|f| f.id);
            after.region = f.map_or(after.region, |f| f.region);
        }
        Ok(Plan::write(vec![Change::Instance { before: Some(before.clone()), after: Some(after) }], json!({ "instance": a.instance })))
    }
}

/// `parent` 参数（move、place 共用）→ 框的实例；`root` = 根空间（None）。
/// 拒绝框是 `me` 自己或在 `me` 里面：实例的父级不能成环（不管是不是节点的第一个实例，包含关系查不到这种环）。
pub fn frame<'a>(snap: &'a Snapshot, p: &str, me: Option<Id>) -> Result<Option<&'a Instance>, String> {
    if p == "root" {
        return Ok(None);
    }
    let find = |id: Id| snap.instances.binary_search_by_key(&id, |i| i.id).ok().map(|k| &snap.instances[k]);
    let f = p.parse::<Id>().ok().and_then(find).ok_or("找不到这个框")?;
    let mut at = Some(f);
    for _ in 0..kb_layout::space::DEPTH {
        let Some(x) = at else { break };
        if Some(x.id) == me {
            return Err("不能放进自己里面的框".into());
        }
        at = x.parent.and_then(find);
    }
    Ok(Some(f))
}
