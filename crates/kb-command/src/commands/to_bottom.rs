//! 命令 to_bottom：把一批实例放到最底层。从上往下一张张放：一起选的几张彼此的上下顺序不变；位置原样，只写 z。一次操作。

use kb_domain::{layer_cmp, Id};
use serde::Deserialize;
use serde_json::{json, Value};

use super::batch::{run_steps, step};
use crate::command::*;

pub struct ToBottom;

#[derive(Deserialize)]
struct Args {
    targets: Vec<Id>,
}

impl Command for ToBottom {
    fn name(&self) -> &'static str {
        "to_bottom"
    }

    fn traits(&self) -> Traits {
        Traits { compound: true, ..Traits::default() }
    }

    fn schema(&self) -> Value {
        obj("把一批实例放到最底层（彼此的上下顺序不变，位置不变）。", &[("targets", ids("实例 id"))], &["targets"])
    }

    fn plan(&self, cx: &Cx, args: Value) -> Result<Plan, String> {
        let a: Args = parse_args(args)?;
        let mut picked: Vec<_> = a.targets.iter().filter_map(|&t| cx.snap.instance(t)).collect();
        picked.sort_unstable_by(|x, y| layer_cmp(y.layer(), x.layer()));
        run_steps(cx, picked.iter().map(|i| step("move", json!({ "instance": i.id, "pos": i.pos, "z": "bottom" }))).collect())
    }
}
