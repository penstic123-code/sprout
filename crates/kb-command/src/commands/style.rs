//! 命令 style：给实例或区域写样式覆盖。

use kb_domain::{Change, Id, Instance, Region};
use serde::Deserialize;
use serde_json::{json, Value};

use crate::command::*;

pub struct Style;

/// 给一个实例或一个区域写样式覆盖（plan.md 5.2）。`style` 是主题 StylePatch 的 TOML 文本，
/// 原样存下；命令层不认识主题，写错的覆盖由画面按"没有覆盖"处理。不填 `style` 就是清掉。
#[derive(Deserialize)]
struct Args {
    target: Id,
    style: Option<String>,
}

impl Command for Style {
    fn name(&self) -> &'static str {
        "style"
    }

    fn schema(&self) -> Value {
        obj("给实例或区域写样式覆盖。", &[("target", string("实例 id 或区域 id")), ("style", string("主题覆盖的 TOML，如 tint = \"sage\"；不填就是清除"))], &["target"])
    }

    fn plan(&self, cx: &Cx, args: Value) -> Result<Plan, String> {
        let a: Args = parse_args(args)?;
        let style = a.style.filter(|s| !s.trim().is_empty());
        let change = if let Some(i) = cx.snap.instances.iter().find(|i| i.id == a.target) {
            Change::Instance { before: Some(i.clone()), after: Some(Instance { style: style.clone(), ..i.clone() }) }
        } else if let Some(r) = cx.snap.regions.get(&a.target) {
            Change::Region { before: Some(r.clone()), after: Some(Region { style: style.clone(), ..r.clone() }) }
        } else {
            return Err("找不到这个实例或区域".into());
        };
        Ok(Plan::write(vec![change], json!({ "target": a.target })))
    }
}
