//! 命令 read_canvas：读一块白板在某个历史版本时的样子（只读，回放走 replay_cache.rs）。

use serde::Deserialize;
use serde_json::Value;

use crate::command::*;

pub struct ReadCanvas;

#[derive(Deserialize)]
struct Args {
    canvas_id: kb_domain::Id,
    rev: u64,
}

impl Command for ReadCanvas {
    fn name(&self) -> &'static str {
        "read_canvas"
    }

    fn traits(&self) -> Traits {
        Traits { reads_store: true, ..Traits::default() }
    }

    fn schema(&self) -> Value {
        obj("读一块白板在某个历史版本时的样子（区域、卡片的标题和正文、位置、关系）。只读。", &[("canvas_id", string("区域 id")), ("rev", integer("版本号"))], &["canvas_id", "rev"])
    }

    fn plan(&self, cx: &Cx, args: Value) -> Result<Plan, String> {
        let a: Args = parse_args(args)?;
        Ok(Plan::read((*cx.replay.canvas_at(cx.store, a.canvas_id, a.rev)?).clone()))
    }
}
