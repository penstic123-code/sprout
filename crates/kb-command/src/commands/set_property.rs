//! 命令 set_property：改一张卡的一个 frontmatter 属性（design/properties.md）。
//! 一次 `Change::Note`，所以和别的改动一样进日志、能撤销。

use serde::Deserialize;
use serde_json::{json, Value};

use crate::{command::*, notes};

pub struct SetProperty;

#[derive(Deserialize)]
struct Args {
    node: String,
    key: String,
    value: Option<String>,
    items: Option<Vec<String>>,
}

impl Command for SetProperty {
    fn name(&self) -> &'static str {
        "set_property"
    }

    fn schema(&self) -> Value {
        obj(
            "改一张卡的一个属性（frontmatter 普通字段，如 due、done、tags）。value 和 items 都不写就是删掉这个属性。",
            &[
                ("node", id("卡片 id 或标题")),
                ("key", string("属性名，如 due；不能是 id、kind、status、title、aliases、relations、children")),
                ("value", string("值，和 frontmatter 一样的写法：2026-11-30 是日期，true / false 是真假，3 是数字，其余是文字")),
                ("items", array("列表值（如 tags），写了就不看 value", string("一项"))),
            ],
            &["node", "key"],
        )
    }

    fn plan(&self, cx: &Cx, args: Value) -> Result<Plan, String> {
        let a: Args = parse_args(args)?;
        if !kb_domain::prop::key_ok(&a.key) {
            return Err(format!("不能用这个属性名：{}", a.key));
        }
        let id = notes::node_id(cx.snap, &a.node)?;
        let raw = match (&a.items, &a.value) {
            (Some(items), _) => Some(kb_domain::prop::list_raw(items)),
            (None, Some(v)) => Some(kb_domain::prop::text_raw(v)),
            (None, None) => None,
        };
        let before = notes::note_of(cx.snap, id);
        let mut after = before.clone();
        let at = after.props.iter().position(|(k, _)| *k == a.key);
        match (at, raw.clone()) {
            (Some(i), Some(r)) => after.props[i].1 = r,
            (None, Some(r)) => after.props.push((a.key.clone(), r)),
            (Some(i), None) => drop(after.props.remove(i)),
            (None, None) => {}
        }
        let shown = raw.as_deref().map_or(Value::Null, |r| kb_domain::prop::value(r).json());
        let out = json!({ "node": id, "key": a.key, "value": shown });
        Ok(if after == before { Plan::read(out) } else { Plan::write(vec![kb_domain::Change::Note { before: Some(before), after: Some(after) }], out) })
    }
}
