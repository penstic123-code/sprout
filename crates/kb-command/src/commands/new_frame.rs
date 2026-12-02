//! 命令 new_frame（工具条"白板"）：建子白板（kind = group，空着也是框，不写标题）、放在 ids 的正中、ids 各自挪进去，一次操作。
//! 挪进去的局部坐标就用它们在 into 空间里的位置：框的局部原点由排版按子项算（kb-layout），彼此的位置不变。ids 为空就放在 at 换算进 into 后的坐标附近、不压邻居的空位（`spot::free_near`）。
//! 结果同 batch：新框的实例在 `results[1].instance`。

use kb_domain::Id;
use kb_layout::space::Spaces;
use serde::Deserialize;
use serde_json::{json, Value};

use super::batch::{run_steps, step};
use crate::{command::*, spot};

pub struct NewFrame;

#[derive(Deserialize)]
struct Args {
    #[serde(default)]
    ids: Vec<Id>,
    here: Option<Id>,
    into: Option<Id>,
    at: [f64; 2],
}

impl Command for NewFrame {
    fn name(&self) -> &'static str {
        "new_frame"
    }

    fn traits(&self) -> Traits {
        Traits { compound: true, ..Traits::default() }
    }

    fn schema(&self) -> Value {
        obj(
            "新建一块子白板，把 ids（实例）收进去（框落在它们正中）；ids 为空就是空白框。",
            &[("ids", ids("要收进去的实例")), ("here", id("at 所在的框，不写是根空间")), ("into", id("新框放进哪个框，不写放根空间")), ("at", pair("没有 ids 时的落点 [x, y]，在 here 空间里"))],
            &["at"],
        )
    }

    fn plan(&self, cx: &Cx, args: Value) -> Result<Plan, String> {
        let a: Args = parse_args(args)?;
        let spaces = Spaces::of(cx.snap, cx.settings.space.geometry());
        let kids: Vec<(Id, [f64; 2])> = cx.snap.instances.iter().filter(|i| a.ids.contains(&i.id)).map(|i| (i.id, spaces.convert(i.parent, a.into, i.pos))).collect();
        let n = kids.len() as f64;
        let mid = if kids.is_empty() { spot::free_near(cx.snap, &cx.settings.space, a.into, spaces.convert(a.here, a.into, a.at), cx.settings.space.slot, &cx.busy()) } else { kids.iter().fold([0.0, 0.0], |c, (_, p)| [c[0] + p[0] / n, c[1] + p[1] / n]) };
        let head = [
            step("create", json!({ "kind": kb_domain::board::KIND })),
            step("place", spot::at_args(cx.snap, &cx.settings.space, mid, a.into, &[("node", json!("$0")), ("style", json!(null))])),
        ];
        let moves = kids.iter().map(|(id, p)| step("move", json!({ "instance": id, "pos": p, "parent": "$1" })));
        run_steps(cx, head.into_iter().chain(moves).collect())
    }
}
