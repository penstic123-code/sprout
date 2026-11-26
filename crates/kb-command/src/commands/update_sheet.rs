//! update_sheet：建一个表格组件，或填 / 改它的格子、加减行列（design/views.md「表格组件」）。格子是组件自己的数据，不是卡；
//! 一次 `Change::Component`，所以不管 AI 一次填多少格都是一次撤销。数据和纯规则在 kb-domain sheet.rs。

use kb_domain::{
    sheet::{self, Edits, Sheet},
    Change, Component, Id,
};
use serde::Deserialize;
use serde_json::{json, Value};

use crate::{command::*, ids::new_id};

pub struct UpdateSheet;

#[derive(Deserialize)]
struct Args {
    component: Option<Id>,
    title: Option<String>,
    region: Option<String>,
    pos: Option<[f64; 2]>,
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
        obj(
            "建一个表格，或改已有的一个：填格子、加行、加列、拿掉行列。一次调用一次撤销，可以整批填。格子的值写原文，类型按值认（数字、日期、true / false、[甲, 乙]）。新建时先 add_cols 再 add_rows。",
            &[
                ("component", id("要改的表格组件 id；不填就新建")),
                ("title", string("表格标题；新建时必填")),
                ("add_cols", array("加列（排在最后）", obj("", &[("key", string("不写就自动取")), ("label", string("列头"))], &["label"]))),
                ("add_rows", array("加行（排在最后）", obj("", &[("key", string("不写就自动取")), ("cells", cell)], &[]))),
                ("set", array("改格子；value 空串 = 清空", obj("", &[("row", string("行 key")), ("col", string("列 key")), ("value", string("原文"))], &["row", "col", "value"]))),
                ("remove", obj("拿掉的行、列", &[("rows", keys("行 key")), ("cols", keys("列 key"))], &[])),
                ("region", id("新建时：放在哪块白板（区域 id 或名字）")),
                ("pos", pair("新建时：中心位置 [x, y]，可省略")),
            ],
            &[],
        )
    }

    fn plan(&self, cx: &Cx, args: Value) -> Result<Plan, String> {
        let a: Args = parse_args(args)?;
        let before = match a.component {
            Some(id) => Some(cx.snap.components.get(&id).filter(|c| c.kind == sheet::KIND).ok_or("找不到这个表格")?.clone()),
            None => None,
        };
        let (mut comp, mut s) = match &before {
            Some(c) => (c.clone(), serde_json::from_str::<Sheet>(&c.data).map_err(|e| format!("表格数据坏了：{e}"))?),
            None => {
                let want = a.region.as_deref().ok_or("新建表格要给 region")?;
                let region = cx.snap.region_named(want).ok_or_else(|| format!("找不到白板：{want}"))?;
                let s = Sheet { title: a.title.clone().ok_or("新建表格要给 title")?, cols: Vec::new(), rows: Vec::new() };
                let pos = a.pos.unwrap_or([region.bounds[0], region.bounds[1]]);
                (Component { id: new_id(), kind: sheet::KIND.into(), region: region.id, parent: None, pos, size: None, data: String::new() }, s)
            }
        };
        if let (Some(t), true) = (a.title, before.is_some()) {
            s.title = t;
        }
        s.apply(a.edits)?;
        comp.data = serde_json::to_string(&s).map_err(|e| e.to_string())?;
        let id = comp.id;
        Ok(Plan::write(vec![Change::Component { before, after: Some(comp) }], json!({ "component": id, "rows": s.rows.iter().map(|r| &r.key).collect::<Vec<_>>(), "cols": s.cols.iter().map(|c| &c.key).collect::<Vec<_>>() })))
    }
}
