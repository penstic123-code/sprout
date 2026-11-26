//! flashcard：做成闪卡 / 取消（design/recall.md「卡包」）。做成 = `flashcard: true`，可同时放进卡包；
//! 取消 = 删掉 `flashcard` 和 `deck`。复习记录不删，再做成闪卡时接着原来的记忆状态排。

use kb_domain::{
    deck::{self, Mark},
    prop,
};
use serde::Deserialize;
use serde_json::{json, Value};

use crate::{command::*, flashcards::*, notes::node_id};

pub struct Flashcard;

#[derive(Deserialize)]
struct Args {
    nodes: Vec<String>,
    on: bool,
    deck: Option<String>,
}

impl Command for Flashcard {
    fn name(&self) -> &'static str {
        "flashcard"
    }

    fn schema(&self) -> Value {
        obj(
            "把卡做成闪卡（标题是问题，正文是答案），或取消。做成时可以同时放进一个卡包，不写就在收集盒。",
            &[("nodes", ids("卡片 id 或标题")), ("on", boolean("true 做成闪卡，false 取消")), ("deck", id("放进哪个卡包，可省略；只在做成时有用"))],
            &["nodes", "on"],
        )
    }

    fn plan(&self, cx: &Cx, args: Value) -> Result<Plan, String> {
        let a: Args = parse_args(args)?;
        let to = a.deck.map(|d| deck_id(cx.snap, &d)).transpose()?;
        let mut changes = Vec::new();
        for n in &a.nodes {
            let id = node_id(cx.snap, n)?;
            if cx.snap.nodes[&id].kind == deck::KIND {
                return Err(format!("卡包不能做成闪卡：{n}"));
            }
            edit_props(cx.snap, &mut changes, id, |p| {
                prop::set(p, deck::MARK, a.on.then(|| Mark::Card.raw()));
                if !a.on || to.is_some() {
                    prop::set(p, deck::DECK, deck_raw(to));
                }
            });
        }
        Ok(Plan::write(changes, json!({ "on": a.on, "count": a.nodes.len() })))
    }
}
