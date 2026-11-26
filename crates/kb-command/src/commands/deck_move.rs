//! deck_move：把闪卡搬进一个卡包，不写卡包就是搬回收集盒（design/recall.md「卡包」）。一张卡只有一个 `deck`，所以搬就是改这一个属性。

use kb_domain::{deck, prop};
use serde::Deserialize;
use serde_json::{json, Value};

use crate::{command::*, flashcards::*};

pub struct DeckMove;

#[derive(Deserialize)]
struct Args {
    cards: Vec<String>,
    deck: Option<String>,
}

impl Command for DeckMove {
    fn name(&self) -> &'static str {
        "deck_move"
    }

    fn schema(&self) -> Value {
        obj("把一批闪卡搬进一个卡包；不写 deck 是搬回收集盒。", &[("cards", ids("闪卡 id 或标题")), ("deck", id("目标卡包 id 或名字，可省略"))], &["cards"])
    }

    fn plan(&self, cx: &Cx, args: Value) -> Result<Plan, String> {
        let a: Args = parse_args(args)?;
        let to = a.deck.map(|d| deck_id(cx.snap, &d)).transpose()?;
        let mut changes = Vec::new();
        for c in &a.cards {
            let (id, _) = card_id(cx.snap, c)?;
            edit_props(cx.snap, &mut changes, id, |p| prop::set(p, deck::DECK, deck_raw(to)));
        }
        Ok(Plan::write(changes, json!({ "deck": to, "moved": a.cards.len() })))
    }
}
