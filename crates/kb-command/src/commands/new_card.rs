//! 命令 new_card：在白板上落点新建一张卡（建卡 + 摆上去，一次操作）。界面的 N 键、工具条"卡片"、双击空白处和 AI 共用这一处规则。
//! pos 是空间 here 的坐标，放进空间 into（换成它的局部坐标）；在框里就进那个框，在根空间就放进 pos 落在的区域。
//! 新卡不写标题：空标题各处显示成灰的"无标题"，用户在卡上直接写。结果同 batch：新实例在 `results[1].instance`。

use kb_domain::Id;
use kb_layout::space::Spaces;
use serde::Deserialize;
use serde_json::{json, Value};

use super::batch::{run_steps, step};
use crate::{command::*, spot};

pub struct NewCard;

#[derive(Deserialize)]
struct Args {
    pos: [f64; 2],
    here: Option<Id>,
    into: Option<Id>,
    kind: Option<String>,
    style: Option<String>,
}

impl Command for NewCard {
    fn name(&self) -> &'static str {
        "new_card"
    }

    fn traits(&self) -> Traits {
        Traits { compound: true, ..Traits::default() }
    }

    fn schema(&self) -> Value {
        obj(
            "在白板落点新建一张空卡并摆上去（一次操作）。",
            &[("pos", pair("落点 [x, y]，在 here 空间里")), ("here", id("落点坐标所在的框（实例 id），不写是根空间")), ("into", id("放进哪个框，不写放根空间")), ("kind", string("卡的类型，不写是普通卡")), ("style", string("样式覆盖（TOML 文本），可省略"))],
            &["pos"],
        )
    }

    fn plan(&self, cx: &Cx, args: Value) -> Result<Plan, String> {
        let a: Args = parse_args(args)?;
        let pos = Spaces::of(cx.snap, cx.settings.space.geometry()).convert(a.here, a.into, a.pos);
        // 普通卡不写 kind：命令层的 kind 是字符串、缺省才取默认，写 null 整批作废。
        let make = a.kind.map_or_else(|| json!({}), |k| json!({ "kind": k }));
        let at = spot::at_args(cx.snap, &cx.settings.space, pos, a.into, &[("node", json!("$0")), ("style", json!(a.style))]);
        run_steps(cx, vec![step("create", make), step("place", at)])
    }
}
