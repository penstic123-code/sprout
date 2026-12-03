//! tint_boards：给旧库里嵌着、没有自己色的子白板各补一个色（规矩在 board_tint.rs）。
//! 每个库第一次打开时跑一次（kb-app `ops` 记标记）；没有要补的就什么都不写。

use serde_json::{json, Value};

use crate::command::*;

pub struct TintBoards;

impl Command for TintBoards {
    fn name(&self) -> &'static str {
        "tint_boards"
    }

    fn traits(&self) -> Traits {
        // raw：补色本身就是 `follow` 那条规矩的结果，不再套一遍。
        Traits { raw: true, ..Traits::default() }
    }

    fn schema(&self) -> Value {
        obj("给嵌在别的框里、没有自己颜色的子白板各取一个颜色（和外面、兄弟不重）。没有要补的就什么都不写。", &[], &[])
    }

    fn plan(&self, cx: &Cx, _: Value) -> Result<Plan, String> {
        Ok(Plan::write(crate::board_tint::backfill(cx.snap, &cx.settings.space), json!({})))
    }
}
