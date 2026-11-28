//! update_view：建一个视图组件，或改它查什么、怎么画（design/views.md）。视图只存"一条查询 × 一种画法"，
//! 卡的数据不在这里；一次 `Change::Component`，可撤销。数据和纯规则在 kb-domain view.rs，行在 view_rows.rs。

use std::collections::BTreeMap;

use kb_domain::{
    view::{self, Selector, Show, Source, Span, View},
    Id,
};
use serde::Deserialize;
use serde_json::{json, Value};

use super::component::{open_or_new, save, At};
use crate::{command::*, schema::{cond, order}};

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
    parent: Option<String>,
}

impl Command for UpdateView {
    fn name(&self) -> &'static str {
        "update_view"
    }

    fn schema(&self) -> Value {
        let shows: Vec<&str> = view::SHOWS.iter().map(|s| s.key()).collect();
        let source_keys: Vec<&str> = view::SOURCES.iter().map(|s| s.key()).collect();
        let query = obj(
            "查什么：view 取存好的查询（如 today、inbox、goals），其余条件加在它上面，规则同 query 命令",
            &[("view", string("存好的查询名")), ("within", id("只看这张枢纽卡的成员")), ("filter", array("条件，都满足才留下", cond())), ("sort", array("排序", order())), ("group", string("按这个属性分列（看板）"))],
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
                ("pos", pair("新建时：中心位置 [x, y]，可省略；放进框时是框里的局部坐标")),
                ("parent", id("新建时：放进哪个框（框的实例 id），要同时给 pos；不写放在根空间。更新时不改所在的空间")),
            ],
            &[],
        )
    }

    fn plan(&self, cx: &Cx, args: Value) -> Result<Plan, String> {
        let a: Args = parse_args(args)?;
        let at = At { region: a.region.as_deref(), pos: a.pos, parent: a.parent.as_deref() };
        let make = || Ok(View { title: a.title.clone().ok_or("新建视图要给 title")?, source: Source::Cards, query: Selector::default(), show: a.show.ok_or("新建视图要给 show")?, span: None, fields: BTreeMap::new(), columns: Vec::new(), limit: None });
        let (before, comp, mut v) = open_or_new(cx, view::KIND, "视图", a.component, at, make)?;
        if let (Some(t), true) = (a.title, before.is_some()) {
            v.title = t;
        }
        v.source = a.source.unwrap_or(v.source);
        v.show = a.show.unwrap_or(v.show);
        v.span = if matches!(v.show, Show::Calendar | Show::Timeline) {
            a.span.or(v.span)
        } else {
            a.span
        };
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
        let id = comp.id;
        Ok(Plan::write(vec![save(before, comp, &v)?], json!({ "component": id, "show": v.show.key() })))
    }
}
