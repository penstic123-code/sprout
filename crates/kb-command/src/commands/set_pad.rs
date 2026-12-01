//! 命令 set_pad：给一批实例换留白档。`style` 写的是整份覆盖（样式文本 + 留白档）：样式原样带上，只换档；档没变的实例不写。一次操作。

use kb_domain::Id;
use serde::Deserialize;
use serde_json::{json, Value};

use super::batch::{run_steps, step};
use crate::command::*;

pub struct SetPad;

#[derive(Deserialize)]
struct Args {
    targets: Vec<Id>,
    /// 档的下标（`[space] pads`）；不写 = 默认档。
    tier: Option<u8>,
}

impl Command for SetPad {
    fn name(&self) -> &'static str {
        "set_pad"
    }

    fn traits(&self) -> Traits {
        Traits { compound: true, ..Traits::default() }
    }

    fn schema(&self) -> Value {
        obj("给一批实例换留白档（紧 / 默认 / 松），样式不动。", &[("targets", ids("实例 id")), ("tier", integer("档的下标；不写是默认档"))], &["targets"])
    }

    fn plan(&self, cx: &Cx, args: Value) -> Result<Plan, String> {
        let a: Args = parse_args(args)?;
        let steps = a.targets.iter().filter_map(|&t| cx.snap.instance(t)).filter(|i| i.pad != a.tier).map(|i| step("style", json!({ "target": i.id, "style": i.style, "pad": a.tier }))).collect();
        run_steps(cx, steps)
    }
}
