//! 命令 lock：锁定 / 解锁一批卡。锁定写属性 locked: true，解锁是删掉这个属性（不留 locked: false）。一次操作。

use kb_domain::Id;
use serde::Deserialize;
use serde_json::{json, Value};

use super::batch::{run_steps, step};
use crate::command::*;

pub struct Lock;

#[derive(Deserialize)]
struct Args {
    nodes: Vec<Id>,
    on: bool,
}

impl Command for Lock {
    fn name(&self) -> &'static str {
        "lock"
    }

    fn traits(&self) -> Traits {
        Traits { compound: true, ..Traits::default() }
    }

    fn schema(&self) -> Value {
        obj("锁定或解锁一批卡（锁定的卡不能被拖、改）。", &[("nodes", ids("卡片 id")), ("on", boolean("true 锁定，false 解锁"))], &["nodes", "on"])
    }

    fn plan(&self, cx: &Cx, args: Value) -> Result<Plan, String> {
        let a: Args = parse_args(args)?;
        let steps = a.nodes.iter().map(|n| step("set_property", if a.on { json!({ "node": n, "key": kb_domain::prop::LOCKED, "value": "true" }) } else { json!({ "node": n, "key": kb_domain::prop::LOCKED }) })).collect();
        run_steps(cx, steps)
    }
}
