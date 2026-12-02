//! deck_delete：删一个卡包，里面的东西往上一层走（design/recall.md「卡包」）：
//! 卡和子卡包改指向它的上一层；顶层卡包删掉时卡回未分类，子卡包成顶层并继承被删包的颜色（自己写了颜色的不动）。
//! 一次操作，撤销一次全回来。

use std::collections::BTreeSet;

use kb_domain::{
    deck::{self, Decks},
    prop,
};
use serde::Deserialize;
use serde_json::{json, Value};

use crate::{command::*, flashcards::*, notes::remove};

pub struct DeckDelete;

#[derive(Deserialize)]
struct Args {
    deck: String,
}

impl Command for DeckDelete {
    fn name(&self) -> &'static str {
        "deck_delete"
    }

    /// 卡包笔记是用户建的，不在白板上，AI、MCP 不能删（AI 能删白板上的东西，见 delete）。
    fn traits(&self) -> Traits {
        Traits { user_only: true, ..Traits::default() }
    }

    fn schema(&self) -> Value {
        obj("删一个闪卡卡包。里面的卡和子卡包移到上一层：子卡包的卡回到它的上层卡包，顶层卡包的卡回到未分类。卡不会被删。", &[("deck", id("卡包 id 或名字"))], &["deck"])
    }

    fn plan(&self, cx: &Cx, args: Value) -> Result<Plan, String> {
        let a: Args = parse_args(args)?;
        let id = deck_id(cx.snap, &a.deck)?;
        let decks = Decks::read(cx.snap);
        let up = decks.home(cx.snap, id);
        let color = decks.color(id).map(prop::text_raw);
        let mut changes = Vec::new();
        let cards: Vec<_> = deck::cards(cx.snap).into_iter().map(|(c, _)| c).filter(|&c| decks.home(cx.snap, c) == Some(id)).collect();
        for &c in &cards {
            edit_props(cx.snap, &mut changes, c, |p| prop::set(p, deck::DECK, deck_raw(up)));
        }
        for d in decks.list.iter().filter(|d| d.parent == Some(id)) {
            // 成了顶层又没写颜色的，接着用被删包的颜色，不让它突然没颜色。
            let inherit = color.clone().filter(|_| up.is_none() && d.color.is_none());
            edit_props(cx.snap, &mut changes, d.id, |p| {
                prop::set(p, deck::DECK, deck_raw(up));
                if inherit.is_some() {
                    prop::set(p, prop::COLOR, inherit);
                }
            });
        }
        changes.extend(remove(cx.snap, &BTreeSet::from([id])));
        Ok(Plan::write(changes, json!({ "deck": id, "moved": cards.len(), "to": up })))
    }
}
