//! update_view：建一个视图组件，或改它查什么、怎么画（design/views.md）。视图只存"一条查询 × 一种画法"，
//! 卡的数据不在这里；一次 `Change::Component`，可撤销。数据和纯规则在 kb-domain view.rs，行在 view_rows.rs。

use std::collections::BTreeMap;

use kb_domain::{
    prop,
    view::{self, Selector, Show, Source, Span, View},
    Change, Component, Id,
};
use serde::Deserialize;
use serde_json::{json, Value};

use crate::{command::*, ids::new_id};

pub struct UpdateView;

#[derive(Deserialize)]
struct Args {
    component: Option<Id>,
    title: Option<String>,
    source: Option<Source>,
    query: Option<Selector>,
    show: Option<Show>,
    span: Option<Span>,
    fields: Option<BTreeMap<String, String>>,
    columns: Option<Vec<String>>,
    limit: Option<usize>,
    region: Option<String>,
    pos: Option<[f64; 2]>,
}

impl Command for UpdateView {
    fn name(&self) -> &'static str {
        "update_view"
    }

    fn schema(&self) -> Value {
        let shows: Vec<&str> = view::SHOWS.iter().map(|s| s.key()).collect();
        let source_keys: Vec<&str> = view::SOURCES.iter().map(|s| s.key()).collect();
        let cond = json!({ "type": "object", "required": ["key", "op"], "properties": {
            "key": string("属性名"), "op": one_of("比较方式", prop::OPS), "value": string("和 frontmatter 一样的写法；today 是今天"),
        } });
        let order = json!({ "type": "object", "required": ["key"], "properties": { "key": string("属性名"), "desc": { "type": "boolean", "description": "从大到小" } } });
        let query = obj(
            "查什么：view 取存好的查询（如 today、inbox、goals），其余条件加在它上面，规则同 query 命令",
            &[("view", string("存好的查询名")), ("within", id("只看这张枢纽卡的成员")), ("filter", array("条件，都满足才留下", cond)), ("sort", array("排序", order)), ("group", string("按这个属性分列（看板）"))],
            &[],
        );
        obj(
            "建一个视图（一组卡 × 一种画法），或改已有的一个。例：给我建一个按标签分列的看板 = show board + query.group tags。视图只存怎么查、怎么画，不存卡。",
            &[
                ("component", id("要改的视图组件 id；不填就新建")),
                ("title", string("视图的标题；新建时必填")),
                ("source", one_of("行从哪来：cards 卡（不写就是它）、progress 所有进度组件、waiting 待确认的整理提议；后两种配 bars / proposals 画法", &source_keys)),
                ("query", query),
                ("show", one_of("画法；新建时必填", &shows)),
                ("span", one_of("日历的月 / 周 / 日、时间线的默认跨度", &view::SPANS)),
                ("fields", json!({ "type": "object", "description": "这个视图自己的字段名：规范名（due、start、done、important、urgent、horizon）→ 卡上的属性名，如 { due: deadline }", "additionalProperties": { "type": "string" } })),
                ("columns", array("表格显示哪些列（属性名）；空数组 = 结果里出现的全部", string("属性名"))),
                ("limit", json!({ "type": "integer", "minimum": 0, "description": "排好序后只留前几行；0 = 不限" })),
                ("region", id("新建时：放在哪块白板（区域 id 或名字）")),
                ("pos", pair("新建时：中心位置 [x, y]，可省略")),
            ],
            &[],
        )
    }

    fn plan(&self, cx: &Cx, args: Value) -> Result<Plan, String> {
        let a: Args = parse_args(args)?;
        let before = match a.component {
            Some(id) => Some(cx.snap.components.get(&id).filter(|c| c.kind == view::KIND).ok_or("找不到这个视图")?.clone()),
            None => None,
        };
        let (mut comp, mut v) = match &before {
            Some(c) => (c.clone(), serde_json::from_str::<View>(&c.data).map_err(|e| format!("视图数据坏了：{e}"))?),
            None => {
                let want = a.region.as_deref().ok_or("新建视图要给 region")?;
                let region = cx.snap.region_named(want).ok_or_else(|| format!("找不到白板：{want}"))?;
                let v = View { title: a.title.clone().ok_or("新建视图要给 title")?, source: Source::Cards, query: Selector::default(), show: a.show.ok_or("新建视图要给 show")?, span: None, fields: BTreeMap::new(), columns: Vec::new(), limit: None };
                // 没给位置就放在区域的左上角：用户之后自己拖。
                let pos = a.pos.unwrap_or([region.bounds[0], region.bounds[1]]);
                (Component { id: new_id(), kind: view::KIND.into(), region: region.id, parent: None, pos, size: None, data: String::new() }, v)
            }
        };
        if let (Some(t), true) = (a.title, before.is_some()) {
            v.title = t;
        }
        v.source = a.source.unwrap_or(v.source);
        v.show = a.show.unwrap_or(v.show);
        v.span = a.span.or(v.span);
        if let Some(q) = a.query {
            if let Some(name) = &q.view {
                cx.settings.views.get(name).ok_or_else(|| format!("没有这个存好的查询：{name}"))?;
            }
            v.query = q;
        }
        if let Some(f) = a.fields {
            if let Some(bad) = f.keys().find(|k| !cx.settings.view.fields.contains_key(*k)) {
                return Err(format!("没有这个字段：{bad}（可用：{}）", cx.settings.view.fields.keys().cloned().collect::<Vec<_>>().join("、")));
            }
            v.fields = f;
        }
        v.columns = a.columns.unwrap_or(v.columns);
        v.limit = a.limit.map_or(v.limit, |n| (n > 0).then_some(n));
        comp.data = serde_json::to_string(&v).map_err(|e| e.to_string())?;
        let id = comp.id;
        Ok(Plan::write(vec![Change::Component { before, after: Some(comp) }], json!({ "component": id, "show": v.show.key() })))
    }
}
