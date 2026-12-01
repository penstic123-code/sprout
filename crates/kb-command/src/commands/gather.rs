//! 命令 gather（目录视图"移到…"、拖到树上另一块白板）：ids（实例）各一步 `move` 到白板 region / parent 上直接摆着，
//! bring 里还没上板的卡各一步 `place`，都落在那里的空位（和收集盒照建议放同一个找法，一张张往工作快照里摆，后一张看得见前一张）。
//! 已经直接摆在目标上的、装着目标的框（含它自己）不挪；跟着选中的框走的不单独挪（祖先也选中的算跟着走）。

use std::collections::HashSet;

use kb_domain::{Id, Instance};
use kb_layout::space::{ancestors, Spaces};
use serde::Deserialize;
use serde_json::{json, Value};

use super::batch::{run_steps, step};
use crate::{command::*, spot};

pub struct Gather;

#[derive(Deserialize)]
struct Args {
    #[serde(default)]
    ids: HashSet<Id>,
    #[serde(default)]
    bring: Vec<Id>,
    region: Id,
    parent: Option<Id>,
}

impl Command for Gather {
    fn name(&self) -> &'static str {
        "gather"
    }

    fn traits(&self) -> Traits {
        Traits { compound: true, ..Traits::default() }
    }

    fn schema(&self) -> Value {
        obj(
            "把实例（ids）移到另一块白板或框上、把还没上板的卡（bring）放上去，都落在那里的空位。",
            &[("ids", ids("要挪的实例")), ("bring", ids("要放上去的卡（笔记 id）")), ("region", id("目标区域 id")), ("parent", id("目标框的实例 id，不写是区域的根空间"))],
            &["region"],
        )
    }

    fn plan(&self, cx: &Cx, args: Value) -> Result<Plan, String> {
        let a: Args = parse_args(args)?;
        let (snap, s) = (cx.snap, &cx.settings.space);
        let (region, parent) = (a.region, a.parent);
        let around: Vec<Id> = parent.map(|f| ancestors(snap, f).map(|i| i.id).collect()).unwrap_or_default();
        // 祖先也选中的卡跟着框走，不单独挪（拖动预览同一条规则：kb_layout::space::lifted）。
        let lifted = kb_layout::space::lifted(snap, &a.ids);
        let moving = |i: &Instance| lifted.contains(&i.id) && !(i.region == region && i.parent == parent) && !around.contains(&i.id);
        let sizes = Spaces::of(snap, s.geometry());
        // 先把要挪的从原处拿开，它们不能互相占位。
        let mut work = snap.clone();
        work.instances.retain(|i| !moving(i));
        let mut out: Vec<_> = snap
            .instances
            .iter()
            .filter(|i| moving(i))
            .map(|i| {
                let pos = spot::room_in(&work, s, region, parent, None, sizes.size(i.id), &Default::default()).pos;
                work.instances.push(Instance { region, parent, pos, ..i.clone() });
                let args = match parent {
                    Some(f) => json!({ "instance": i.id, "pos": pos, "parent": f }),
                    None => json!({ "instance": i.id, "pos": pos, "parent": "root", "region": region }),
                };
                step("move", args)
            })
            .collect();
        for &node in &a.bring {
            let pos = spot::room_in(&work, s, region, parent, None, s.geometry().slot, &Default::default()).pos;
            // 工作快照里占住这一格（实例 id 借节点的：只为找空位，不会写出去）。
            work.instances.push(Instance { id: node, node, region, parent, pos, size: None, style: None, pad: None, z: None });
            let args = match parent {
                Some(f) => json!({ "node": node, "pos": pos, "parent": f }),
                None => json!({ "node": node, "pos": pos, "region": region }),
            };
            out.push(step("place", args));
        }
        run_steps(cx, out)
    }
}
