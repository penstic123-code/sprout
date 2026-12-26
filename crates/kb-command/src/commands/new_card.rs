//! 命令 new_card：在白板上落点新建一张卡（建卡 + 摆上去，一次操作）。界面的 N 键、工具条"卡片"、双击空白处和 AI 共用这一处规则。
//! pos 是空间 here 的坐标，放进空间 into（换成它的局部坐标）；在框里就进那个框，在根空间就放进 pos 落在的区域。
//! 新卡不写标题：空标题各处显示成灰的"无标题"，用户在卡上直接写。结果同 batch：新实例在 `results[1].instance`。

use kb_domain::Id;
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
    title: Option<String>,
    body: Option<String>,
    from: Option<Id>,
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
            "在白板落点新建一张卡并摆上去（一次操作）。",
            &[
                ("pos", pair("落点 [x, y]，在 here 空间里")),
                ("here", id("落点坐标所在的框（实例 id），不写是根空间")),
                ("into", id("放进哪个框，不写放根空间")),
                ("kind", string("卡的类型，不写是普通卡")),
                ("style", string("样式覆盖（TOML 文本），可省略")),
                ("title", string("标题，可省略")),
                ("body", string("正文，可省略")),
                ("from", id("起点卡片 id，建好后从它连向新卡，可省略")),
            ],
            &["pos"],
        )
    }

    fn plan(&self, cx: &Cx, args: Value) -> Result<Plan, String> {
        let a: Args = parse_args(args)?;
        let pos = cx.geo().spaces(cx.snap).convert(a.here, a.into, a.pos);
        // 普通卡不写 kind：命令层的 kind 是字符串、缺省才取默认，写 null 整批作废。
        let mut make = serde_json::Map::new();
        if let Some(k) = a.kind {
            make.insert("kind".into(), json!(k));
        }
        if let Some(t) = a.title {
            make.insert("title".into(), json!(t));
        }
        if let Some(b) = a.body {
            make.insert("body".into(), json!(b));
        }
        let at = spot::at_args(cx.snap, &cx.settings.space, pos, a.into, &[("node", json!("$0")), ("style", json!(a.style))]);
        let mut steps = vec![step("create", Value::Object(make)), step("place", at)];
        if let Some(from_node) = a.from {
            steps.push(step("connect", json!({ "from": from_node, "to": "$0" })));
        }
        run_steps(cx, steps)
    }
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;

    use kb_domain::{Actor, Store};
    use serde_json::json;

    use crate::{commands::tests::MemStore, Ctx, Engine, Settings};

    #[test]
    fn new_card_with_title_body_and_from_connects_atomically() {
        let store = Arc::new(MemStore::default());
        let e = Engine::new(store.clone(), Settings::load(None).unwrap());
        let u = Ctx::new(Actor::User);

        let first = e.exec("new_card", json!({ "pos": [0.0, 0.0], "title": "起点卡", "body": "正文内容" }), &u).unwrap();
        let src_node: kb_domain::Id = first["results"][0]["id"].as_str().unwrap().parse().unwrap();
        let src_inst: kb_domain::Id = first["results"][1]["instance"].as_str().unwrap().parse().unwrap();
        let snap = store.snapshot();
        assert_eq!(snap.nodes[&src_node].title, "起点卡");
        assert_eq!(snap.nodes[&src_node].body, "正文内容");
        assert_eq!(snap.instance(src_inst).unwrap().pos, [0.0, 0.0]);

        let second = e.exec("new_card", json!({ "pos": [300.0, 0.0], "from": src_node }), &u).unwrap();
        let dst_node: kb_domain::Id = second["results"][0]["id"].as_str().unwrap().parse().unwrap();
        let dst_inst: kb_domain::Id = second["results"][1]["instance"].as_str().unwrap().parse().unwrap();
        let snap = store.snapshot();
        assert_eq!(snap.instance(dst_inst).unwrap().pos, [300.0, 0.0]);
        assert!(snap.relations.iter().any(|r| r.from == src_node && r.to == dst_node));
    }
}
