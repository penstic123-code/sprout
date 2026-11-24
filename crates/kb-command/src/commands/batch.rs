use serde::Deserialize;
use serde_json::{json, Value};

use crate::{command::*, commands::find};

pub struct Batch;

#[derive(Deserialize)]
struct Step {
    name: String,
    #[serde(default)]
    args: Value,
}

#[derive(Deserialize)]
struct Args {
    commands: Vec<Step>,
}

impl Command for Batch {
    fn name(&self) -> &'static str {
        "batch"
    }

    fn schema(&self) -> Value {
        json!({ "commands": "[{ name, args }]: one operation, all succeed or none; do not touch the same object twice" })
    }

    fn plan(&self, cx: &Cx, args: Value) -> Result<Plan, String> {
        let a: Args = parse_args(args)?;
        let mut changes = Vec::new();
        let mut outputs = Vec::new();
        for s in a.commands {
            let cmd = find(&s.name).filter(|c| !matches!(c.name(), "undo" | "redo" | "batch")).ok_or_else(|| format!("批量里不能用命令：{}", s.name))?;
            let p = cmd.plan(cx, s.args)?;
            changes.extend(p.changes);
            outputs.push(p.output);
        }
        Ok(Plan::write(changes, json!({ "results": outputs })))
    }
}
