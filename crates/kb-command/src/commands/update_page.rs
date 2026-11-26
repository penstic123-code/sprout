//! update_page：建、改名、删一张自建页面，往上加块、拿掉块（design/views.md「页面」）。
//! 页面是带 `page` 标记的区域，上面的块是组件表里的行（`pos` 是页面坐标）：不加表、不加 Change，一次调用 = 一次撤销。
//! 照模板建（`template`）：模板和"加一块"的几种是数据，读法在 page_template.rs。挪块、改大小走 move（拖卡、拖组件只有一个入口）。

use kb_domain::{Change, Id, Region};
use serde::Deserialize;
use serde_json::{json, Value};

use crate::{
    command::*,
    ids::new_id,
    page_template::{self, Block},
};

pub struct UpdatePage;

#[derive(Deserialize)]
struct Args {
    page: Option<String>,
    name: Option<String>,
    template: Option<String>,
    #[serde(default)]
    remove: bool,
    #[serde(default)]
    add: Vec<Block>,
    #[serde(default)]
    drop: Vec<Id>,
}

impl Command for UpdatePage {
    fn name(&self) -> &'static str {
        "update_page"
    }

    fn schema(&self) -> Value {
        let block = obj(
            "一块：一个组件。at、size 是格子数（页面 30 格宽）",
            &[("kind", one_of("组件种类", &["view", "sheet", "progress", "relation_board"])), ("at", pair("左上角在第几格 [列, 行]；不写放到页面最下面")), ("size", pair("几格宽、几格高")), ("data", json!({ "type": "object", "description": "那种组件的数据，视图同 update_view 的字段（title、show、query……），表格是 { title, cols: [{ key, label }], rows: [{ key, cells }] }" }))],
            &["kind", "size", "data"],
        );
        obj(
            "建一张自建页面（不写 page），或改已有的一张：改名、删掉（连同上面的块）、加块、拿掉块。页面上只放组件（视图、进度……），卡经视图出现在页面上。",
            &[
                ("page", id("要改的页面（区域 id 或名字）；不写就新建")),
                ("name", string("页面名；新建时不写就用模板名或「页面」")),
                ("template", string("新建时照这个模板建（如 home）")),
                ("remove", boolean("删掉这张页面和上面的块")),
                ("add", array("加的块", block)),
                ("drop", ids("拿掉的块（组件 id）")),
            ],
            &[],
        )
    }

    fn plan(&self, cx: &Cx, args: Value) -> Result<Plan, String> {
        let a: Args = parse_args(args)?;
        let cfg = &cx.settings.page;
        let mut changes = Vec::new();
        let (region, mut blocks) = match a.page.as_deref() {
            Some(key) => {
                let r = cx.snap.region_named(key).filter(|r| r.page.is_some()).ok_or_else(|| format!("没有这张页面：{key}"))?;
                if a.template.is_some() {
                    return Err("template 只在新建时用".into());
                }
                (r.clone(), Vec::new())
            }
            None => {
                let t = a.template.as_deref().map(page_template::template).transpose()?;
                let base = a.name.clone().or_else(|| t.as_ref().map(|t| t.name.clone())).unwrap_or_else(|| "页面".into());
                let r = Region { id: new_id(), name: super::keep::free_name(cx, &base), bounds: [0.0, 0.0, cfg.width, cfg.width], style: None, page: Some(a.template.clone().unwrap_or_default()) };
                changes.push(Change::Region { before: None, after: Some(r.clone()) });
                (r, t.map(|t| t.blocks).unwrap_or_default())
            }
        };
        let on_page = |id: &Id| cx.snap.components.get(id).filter(|c| c.region == region.id);
        if a.remove {
            // 删页面：上面的组件、笔迹一起删，一次撤销全回来。
            changes.extend(cx.snap.components.values().filter(|c| c.region == region.id).map(|c| Change::Component { before: Some(c.clone()), after: None }));
            changes.extend(cx.snap.strokes.values().filter(|s| s.region == region.id).map(|s| Change::Stroke { before: Some(s.clone()), after: None }));
            changes.push(Change::Region { before: Some(region.clone()), after: None });
            return Ok(Plan::write(changes, json!({ "page": region.id, "removed": true })));
        }
        if let (Some(name), true) = (a.name, a.page.is_some()) {
            let name = name.trim();
            if name.is_empty() {
                return Err("页面名不能是空的".into());
            }
            changes.push(Change::Region { before: Some(region.clone()), after: Some(Region { name: name.into(), ..region.clone() }) });
        }
        for id in &a.drop {
            let c = on_page(id).ok_or_else(|| format!("这张页面上没有这一块：{id}"))?;
            changes.push(Change::Component { before: Some(c.clone()), after: None });
        }
        blocks.extend(a.add);
        // 不写 at 的块一块接一块往下排，从页面现有的最下沿开始（拿掉的块不算）。
        let kept = cx.snap.components.values().filter(|c| c.region == region.id && !a.drop.contains(&c.id));
        let mut next = page_template::bottom(kept, cfg);
        let mut made = Vec::new();
        for b in &blocks {
            let at = b.at.unwrap_or([0.0, next]);
            let c = page_template::component(b, at, region.id, cfg)?;
            next = next.max(at[1] + (c.size.map_or(0.0, |s| s[1]) / cfg.grid).ceil());
            made.push(c.id);
            changes.push(Change::Component { before: None, after: Some(c) });
        }
        if changes.is_empty() {
            return Err("没有要改的".into());
        }
        Ok(Plan::write(changes, json!({ "page": region.id, "components": made })))
    }
}
