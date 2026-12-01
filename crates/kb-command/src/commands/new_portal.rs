//! 命令 new_portal（工具条"传送门"）：在落点放下指向 `to` 的传送门组件，落在展开的框里就进那个框，一次撤销。落点规则同 new_card。

use kb_domain::Id;
use kb_layout::space::Spaces;
use serde::Deserialize;
use serde_json::{json, Value};

use super::batch::{run_steps, step};
use crate::{command::*, spot};

pub struct NewPortal;

#[derive(Deserialize)]
struct Args {
    to: Id,
    pos: [f64; 2],
    here: Option<Id>,
    into: Option<Id>,
}

impl Command for NewPortal {
    fn name(&self) -> &'static str {
        "new_portal"
    }

    fn traits(&self) -> Traits {
        Traits { compound: true, ..Traits::default() }
    }

    fn schema(&self) -> Value {
        obj("在落点放一个传送门，指向 to。", &[("to", id("目的地（区域、框实例或卡）")), ("pos", pair("落点 [x, y]，在 here 空间里")), ("here", id("落点所在的框，不写是根空间")), ("into", id("放进哪个框，不写放根空间"))], &["to", "pos"])
    }

    fn plan(&self, cx: &Cx, args: Value) -> Result<Plan, String> {
        let a: Args = parse_args(args)?;
        let pos = Spaces::of(cx.snap, cx.settings.space.geometry()).convert(a.here, a.into, a.pos);
        run_steps(cx, vec![step("update_portal", spot::at_args(cx.snap, &cx.settings.space, pos, a.into, &[("to", json!(a.to))]))])
    }
}
