//! settle：全库收拾一遍，让包含关系和空间父级对上（design/space-build.md 一条不变式）。
//! 打开知识库后命令线程的第一件事（kb-app `ops.rs`）和每日整理第 ① 步各跑一次；旧库第一次跑是把有包含关系的卡收进各自的框（一次操作，可撤销）。

use serde_json::{json, Value};

use crate::command::*;

pub struct Settle;

impl Command for Settle {
    fn name(&self) -> &'static str {
        "settle"
    }

    fn traits(&self) -> Traits {
        Traits { raw: true, ..Traits::default() }
    }

    fn schema(&self) -> Value {
        obj("全库收拾一遍：包含关系和白板上的空间父级对不上的卡，挪到该在的框里。没有要动的就什么都不写。", &[], &[])
    }

    fn plan(&self, cx: &Cx, _: Value) -> Result<Plan, String> {
        Ok(Plan::write(crate::nest::settle(cx.snap, &cx.settings.space), json!({})))
    }
}
