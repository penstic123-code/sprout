//! 命令 arrange（Ctrl+L）：力导向排一块空间里的东西（坐标都是这个空间的局部坐标）。边：两头都在这里的关系，权重 1
//! （主题的权重只管画哪条线，不管排法）；pinned 的实例钉住不动。就是一批普通的 `move`，一次撤销；没有要挪的就什么也不做。
//! 数据库重建后把笔记摆回白板（kb-app `restore.rs`）也先摆成方格、再走这一条。

use std::collections::{HashMap, HashSet};

use kb_domain::Id;
use serde::Deserialize;
use serde_json::{json, Value};

use super::batch::{run_steps, step};
use crate::command::*;

pub struct Arrange;

#[derive(Deserialize)]
struct Args {
    /// 框的实例 id；不写是根空间。
    space: Option<Id>,
    region: Id,
    #[serde(default)]
    pinned: HashSet<Id>,
    /// 节点间距（世界坐标）：布局的疏密，调用方按主题给。
    spacing: f64,
}

impl Command for Arrange {
    fn name(&self) -> &'static str {
        "arrange"
    }

    fn traits(&self) -> Traits {
        Traits { compound: true, ..Traits::default() }
    }

    fn schema(&self) -> Value {
        obj(
            "力导向排一块空间里的卡（有关系的靠近），一次操作、可撤销。",
            &[("region", id("区域 id")), ("space", id("框的实例 id，不写是根空间")), ("pinned", ids("钉住不动的实例")), ("spacing", number("节点间距（世界坐标）"))],
            &["region", "spacing"],
        )
    }

    fn plan(&self, cx: &Cx, args: Value) -> Result<Plan, String> {
        let a: Args = parse_args(args)?;
        let snap = cx.snap;
        let here: Vec<_> = snap.instances.iter().filter(|i| i.parent == a.space && i.region == a.region).collect();
        let inst_of: HashMap<Id, Id> = here.iter().map(|i| (i.node, i.id)).collect();
        let edges = snap.relations.iter().filter(|r| r.live()).filter_map(|r| Some(kb_layout::Edge { a: *inst_of.get(&r.from)?, b: *inst_of.get(&r.to)?, weight: 1.0, lane: 0 })).collect();
        let nodes = here.iter().map(|i| kb_layout::Node { id: i.id, pos: i.pos, pinned: a.pinned.contains(&i.id) }).collect();
        let force = kb_layout::get("force").ok_or("力导向布局没注册")?;
        let moves: Vec<_> = force.run(&kb_layout::Input { nodes, edges, spacing: a.spacing }).into_iter().map(|(inst, pos)| step("move", json!({ "instance": inst, "pos": pos }))).collect();
        run_steps(cx, moves)
    }
}
