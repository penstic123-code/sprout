//! read_component：读一个组件在某个历史版本时的数据（聊天里的 ProgressRef 按版本画进度卡）。只读，走回放缓存。

use serde::Deserialize;
use serde_json::Value;

use crate::command::*;

pub struct ReadComponent;

#[derive(Deserialize)]
struct Args {
    component_id: kb_domain::Id,
    rev: u64,
}

impl Command for ReadComponent {
    fn name(&self) -> &'static str {
        "read_component"
    }

    fn traits(&self) -> Traits {
        Traits { reads_store: true, ..Traits::default() }
    }

    fn schema(&self) -> Value {
        obj("读一个组件（如进度）在某个历史版本时的数据。只读。", &[("component_id", string("组件 id")), ("rev", integer("版本号"))], &["component_id", "rev"])
    }

    fn plan(&self, cx: &Cx, args: Value) -> Result<Plan, String> {
        let a: Args = parse_args(args)?;
        Ok(Plan::read((*cx.replay.component_at(cx.store, a.component_id, a.rev)?).clone()))
    }
}
