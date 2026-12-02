//! deck_move：搬进一个卡包（design/recall.md「卡包」）。搬闪卡（`cards`，不写目标是回未分类）或搬一个卡包
//! （`move_deck`，不写目标是回顶层）。所在的包只有 `deck` 一个属性，所以搬就是改它；能不能放进去只问 `Decks::check_nest`。

use kb_domain::{
    deck::{self, Decks},
    prop,
};
use serde::Deserialize;
use serde_json::{json, Value};

use crate::{command::*, flashcards::*};

pub struct DeckMove;

#[derive(Deserialize)]
struct Args {
    #[serde(default)]
    cards: Vec<String>,
    move_deck: Option<String>,
    deck: Option<String>,
}

impl Command for DeckMove {
    fn name(&self) -> &'static str {
        "deck_move"
    }

    fn schema(&self) -> Value {
        obj(
            "把一批闪卡，或一个卡包，搬进另一个卡包。cards 和 move_deck 只写一个。不写 deck：闪卡回未分类，卡包回顶层。卡包层数不限，里面的子卡包跟着一起搬；卡包不能放进自己或自己下面。",
            &[("cards", ids("闪卡 id 或标题")), ("move_deck", id("要搬的卡包 id 或名字")), ("deck", id("目标卡包 id 或名字，可省略"))],
            &[],
        )
    }

    fn plan(&self, cx: &Cx, args: Value) -> Result<Plan, String> {
        let a: Args = parse_args(args)?;
        if a.cards.is_empty() == a.move_deck.is_none() {
            return Err("cards 和 move_deck 要写、且只写一个".into());
        }
        let to = a.deck.map(|d| deck_id(cx.snap, &d)).transpose()?;
        let mut changes = Vec::new();
        if let Some(m) = a.move_deck {
            let id = deck_id(cx.snap, &m)?;
            let decks = Decks::read(cx.snap);
            decks.check_nest(id, to)?;
            // 回到顶层又没自己写颜色的，接着用原来看到的颜色（同删上层包时的继承），不让它突然没颜色。
            let inherit = decks.get(id).filter(|d| to.is_none() && d.color.is_none()).and_then(|_| decks.color(id)).map(prop::text_raw);
            edit_props(cx.snap, &mut changes, id, |p| {
                prop::set(p, deck::DECK, deck_raw(to));
                if inherit.is_some() {
                    prop::set(p, prop::COLOR, inherit);
                }
            });
            return Ok(Plan::write(changes, json!({ "deck": to, "moved_deck": id })));
        }
        for c in &a.cards {
            let (id, _) = card_id(cx.snap, c)?;
            edit_props(cx.snap, &mut changes, id, |p| prop::set(p, deck::DECK, deck_raw(to)));
        }
        Ok(Plan::write(changes, json!({ "deck": to, "moved": a.cards.len() })))
    }
}
