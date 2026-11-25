//! 命令 style：给实例或区域写样式覆盖。

use kb_domain::{Change, Id, Instance, Region};
use serde::Deserialize;
use serde_json::{json, Value};

use crate::command::*;

pub struct Style;

/// 给一个实例或一个区域写样式覆盖（design/visual.md 5.2）。`style` 是主题 StylePatch 的 TOML 文本，
/// 原样存下；命令层不认识主题，写错的覆盖由画面按"没有覆盖"处理。
/// `pad` 是框的留白档（design/canvas-objects.md「框的样式和背景」）：改框的大小，属于几何，所以单独一列、不在覆盖文本里；
/// 只有实例有。两样合起来是这个对象的整份覆盖：不填就是清掉（调色盘改一样时把另一样原样带上）。
#[derive(Deserialize)]
struct Args {
    target: Id,
    style: Option<String>,
    pad: Option<u8>,
}

impl Command for Style {
    fn name(&self) -> &'static str {
        "style"
    }

    fn schema(&self) -> Value {
        obj(
            "给实例或区域写样式覆盖（整份替换）。",
            &[
                ("target", string("实例 id 或区域 id")),
                ("style", string("主题覆盖的 TOML，如 tint = \"sage\"；框还可写 frame = \"rule\"（框的皮肤）；不填就是清除")),
                ("pad", integer("框的留白档：设置 [space] pads 的下标（0 紧、1 松）；不填是标准。只有实例有")),
            ],
            &["target"],
        )
    }

    fn plan(&self, cx: &Cx, args: Value) -> Result<Plan, String> {
        let a: Args = parse_args(args)?;
        let style = a.style.filter(|s| !s.trim().is_empty());
        let change = if let Some(i) = cx.snap.instance(a.target) {
            Change::Instance { before: Some(i.clone()), after: Some(Instance { style: style.clone(), pad: a.pad, ..i.clone() }) }
        } else if let Some(r) = cx.snap.regions.get(&a.target).filter(|_| a.pad.is_none()) {
            Change::Region { before: Some(r.clone()), after: Some(Region { style: style.clone(), ..r.clone() }) }
        } else {
            return Err("找不到这个实例或区域（区域没有留白档）".into());
        };
        Ok(Plan::write(vec![change], json!({ "target": a.target })))
    }
}
