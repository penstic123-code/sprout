//! erase：橡皮擦抹掉的笔迹。一次抬笔抹掉的合成一个操作，一次撤销全回来。

use kb_domain::{Change, Id};
use serde::Deserialize;
use serde_json::{json, Value};

use crate::command::*;

pub struct Erase;

#[derive(Deserialize)]
struct Args {
    strokes: Vec<Id>,
}

impl Command for Erase {
    fn name(&self) -> &'static str {
        "erase"
    }

    fn schema(&self) -> Value {
        obj("抹掉白板上的几条笔迹。", &[("strokes", array("笔迹 id", json!({ "type": "string", "description": "笔迹 id" })))], &["strokes"])
    }

    fn plan(&self, cx: &Cx, args: Value) -> Result<Plan, String> {
        let a: Args = parse_args(args)?;
        let changes: Vec<Change> = a.strokes.iter().filter_map(|id| cx.snap.strokes.get(id)).map(|s| Change::Stroke { before: Some(s.clone()), after: None }).collect();
        if changes.is_empty() {
            return Err("没有要抹的笔迹".into());
        }
        Ok(Plan::write(changes, json!({ "erased": a.strokes })))
    }
}
