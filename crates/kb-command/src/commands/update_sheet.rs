//! update_sheet：建一个表格组件，或填 / 改它的格子、加减行列（design/views.md「表格组件」）。格子是组件自己的数据，不是卡；
//! 一次 `Change::Component`，所以不管 AI 一次填多少格都是一次撤销。数据和纯规则在 kb-domain sheet.rs。

use kb_domain::{
    sheet::{self, Edits, Sheet},
    Id,
};
use serde::Deserialize;
use serde_json::{json, Value};

use super::component::{open_or_new, save, At};
use crate::command::*;

pub struct UpdateSheet;

#[derive(Deserialize)]
struct Args {
    component: Option<Id>,
    title: Option<String>,
    region: Option<String>,
    pos: Option<[f64; 2]>,
    parent: Option<String>,
    #[serde(flatten)]
    edits: Edits,
}

impl Command for UpdateSheet {
    fn name(&self) -> &'static str {
        "update_sheet"
    }

    fn schema(&self) -> Value {
        let cell = json!({ "type": "object", "additionalProperties": { "type": "string" }, "description": "列 key → 格子的值" });
        let keys = |d: &str| array(d, string("key"));
        obj_placed(
            "建或改表格，可整批填（一次调用一次撤销）。值写原文，类型按值认（数字、日期、true/false、[甲, 乙]）。新建时先 add_cols 再 add_rows。",
            &[
                ("component", id("要改的组件 id，不填新建")),
                ("title", string("表格标题；新建时必填")),
                ("add_cols", array("加列（排在最后）", obj("", &[("key", string("不写就自动取")), ("label", string("列头"))], &["label"]))),
                ("add_rows", array("加行（排在最后）", obj("", &[("key", string("不写就自动取")), ("cells", cell)], &[]))),
                ("set", array("改格子；value 空串 = 清空", obj("", &[("row", string("行 key")), ("col", string("列 key")), ("value", string("原文"))], &["row", "col", "value"]))),
                ("remove", obj("拿掉的行、列", &[("rows", keys("行 key")), ("cols", keys("列 key"))], &[])),
            ],
            &[],
        )
    }

    fn plan(&self, cx: &Cx, args: Value) -> Result<Plan, String> {
        let a: Args = parse_args(args)?;
        let at = At { region: a.region.as_deref(), pos: a.pos, parent: a.parent.as_deref() };
        let make = || Ok(Sheet { title: a.title.clone().ok_or("新建表格要给 title")?, cols: Vec::new(), rows: Vec::new() });
        let (before, comp, mut s) = open_or_new(cx, sheet::KIND, "表格", a.component, at, make)?;
        if let (Some(t), true) = (a.title, before.is_some()) {
            s.title = t;
        }
        s.apply(a.edits)?;
        let id = comp.id;
        Ok(Plan::write(vec![save(before, comp, &s)?], json!({ "component": id, "rows": s.rows.iter().map(|r| &r.key).collect::<Vec<_>>(), "cols": s.cols.iter().map(|c| &c.key).collect::<Vec<_>>() })))
    }
}
