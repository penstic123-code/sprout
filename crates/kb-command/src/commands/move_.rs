//! 命令 move：移动白板上的一个实例或组件（拖动松手、整理布局、四角缩放、页面上改组件大小都走它）。

use kb_domain::{Change, Component, Id, Instance, Snapshot};
use serde::Deserialize;
use serde_json::{json, Value};

use crate::command::*;

pub struct Move;

#[derive(Deserialize)]
struct Args {
    /// 实例 id 或组件 id（都是 ULID，不会重）。
    instance: Id,
    pos: [f64; 2],
    /// 换到哪个框（框的实例 id）；`root` = 根空间；不写 = 不换。pos 是新空间的局部坐标。
    parent: Option<String>,
    /// 新的尺寸 [宽, 高]（世界单位，所在空间的局部坐标）；不写 = 不改。四角缩放（design/canvas-objects.md「交互」）、
    /// 页面上改组件大小（design/views.md「页面」）共用这一个参数：拖位置、改大小只有 move 一个入口。
    size: Option<[f64; 2]>,
}

impl Command for Move {
    fn name(&self) -> &'static str {
        "move"
    }

    fn schema(&self) -> Value {
        obj(
            "移动白板上的一个实例或组件；带 parent 就是拖进或拖出框（包含关系跟着变），带 size 同时改大小。",
            &[
                ("instance", id("实例 id 或组件 id")),
                ("pos", pair("中心位置 [x, y]，是所在空间的局部坐标")),
                ("parent", id("换到哪个框（框的实例 id）；root 是根空间；不写不换")),
                ("size", pair("新的尺寸 [宽, 高]；不写不改")),
            ],
            &["instance", "pos"],
        )
    }

    fn plan(&self, cx: &Cx, args: Value) -> Result<Plan, String> {
        let a: Args = parse_args(args)?;
        let pos = super::check_pos(a.pos)?;
        let size = a.size.map(super::check_size).transpose()?;
        if let Some(before) = cx.snap.components.get(&a.instance) {
            let mut after = Component { pos, size: size.or(before.size), ..before.clone() };
            if let Some(p) = a.parent.as_deref() {
                let f = frame(cx.snap, p, None)?;
                after.parent = f.map(|f| f.id);
                after.region = f.map_or(after.region, |f| f.region);
            }
            return Ok(Plan::write(vec![Change::Component { before: Some(before.clone()), after: Some(after) }], json!({ "instance": a.instance })));
        }
        let before = cx.snap.instance(a.instance).ok_or("找不到实例或组件")?;
        let mut after = Instance { pos, size: size.or(before.size), ..before.clone() };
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
    let f = p.parse::<Id>().ok().and_then(|id| snap.instance(id)).ok_or("找不到这个框")?;
    if kb_layout::space::ancestors(snap, f.id).any(|x| Some(x.id) == me) {
        return Err("不能放进自己里面的框".into());
    }
    Ok(Some(f))
}
