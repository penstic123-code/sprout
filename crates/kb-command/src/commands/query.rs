//! 命令 query：按属性筛选、排序、分组一组卡（design/properties.md）。只读。
//! 表格 / 看板 / 画廊（P16）读它的结果换画法；"今天"（P14）是 `{ view: "today" }`。

use serde::Deserialize;
use serde_json::{json, Value};

use crate::{command::*, props, query};

pub struct Query;

#[derive(Deserialize)]
struct Args {
    view: Option<String>,
    within: Option<String>,
    #[serde(default)]
    filter: Vec<query::Cond>,
    sort: Option<Vec<query::Order>>,
    group: Option<String>,
    today: Option<String>,
    #[serde(default = "hundred")]
    limit: usize,
}

fn hundred() -> usize {
    100
}

impl Command for Query {
    fn name(&self) -> &'static str {
        "query"
    }

    fn schema(&self) -> Value {
        let cond = json!({ "type": "object", "required": ["key", "op"], "properties": {
            "key": string("属性名；title、kind、status 是卡本身的"),
            "op": one_of("比较方式；ne 时缺这个属性也算，has 是列表里有这一项或文字里含这段", query::OPS),
            "value": string("和 frontmatter 一样的写法，如 2026-11-30、true、3；today 是今天"),
        } });
        let order = json!({ "type": "object", "required": ["key"], "properties": {
            "key": string("属性名"),
            "desc": { "type": "boolean", "description": "从大到小" },
        } });
        obj(
            "按 frontmatter 属性筛选、排序、分组一组卡，返回卡（带属性）、列（属性名和类型）、分组。view 取存好的查询（如 today：到期不晚于今天且没做完），其余参数加在它上面。",
            &[
                ("view", string("存好的查询名，如 today")),
                ("within", string("只看这张枢纽卡的成员（id 或标题）；不写就是所有卡")),
                ("filter", array("条件，都满足才留下", cond)),
                ("sort", array("排序，依次比较；缺属性的排最后", order)),
                ("group", string("按这个属性分组（看板的列）")),
                ("today", string("今天的日期 YYYY-MM-DD；不写用本机日期")),
                ("limit", integer("最多返回几张，默认 100")),
            ],
            &[],
        )
    }

    fn plan(&self, cx: &Cx, args: Value) -> Result<Plan, String> {
        let a: Args = parse_args(args)?;
        let mut q = match &a.view {
            Some(v) => cx.settings.views.get(v).cloned().ok_or_else(|| format!("没有这个存好的查询：{v}"))?,
            None => query::Query::default(),
        };
        q.within = a.within.or(q.within);
        q.filter.extend(a.filter);
        q.sort = a.sort.unwrap_or(q.sort);
        q.group = a.group.or(q.group);
        let today = a.today.unwrap_or_else(|| chrono::Local::now().format("%Y-%m-%d").to_string());
        let rows = query::run(cx.snap, &q, &today)?;
        let shown = &rows.cards[..rows.cards.len().min(a.limit)];
        let mut columns: Vec<(String, &str)> = Vec::new();
        for (k, raw) in shown.iter().filter_map(|id| cx.snap.props.get(id)).flatten() {
            if !columns.iter().any(|(c, _)| c == k) {
                columns.push((k.clone(), props::value(raw).kind()));
            }
        }
        let cards: Vec<Value> = shown.iter().map(|id| json!({ "id": id, "title": cx.snap.nodes[id].title, "props": props::of(cx.snap, *id) })).collect();
        let mut out = json!({ "total": rows.cards.len(), "cards": cards, "columns": columns.iter().map(|(k, t)| json!({ "key": k, "type": t })).collect::<Vec<_>>() });
        if let Some(groups) = rows.groups {
            out["groups"] = groups.into_iter().map(|(v, ids)| json!({ "value": v, "cards": ids })).collect();
        }
        Ok(Plan::read(out))
    }
}
