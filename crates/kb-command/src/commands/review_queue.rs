//! review_queue：现在该复习哪些卡（只读，roadmap P12，design/recall.md）。只给标题：闪卡页先只露标题，揭开时再 `read`。
//! 哪些算闪卡：`flashcard: true`（待收卡不算，kb-domain deck.rs）；写了卡包只出这一包和它下面各层。到期的按到期先后，新卡按建卡先后（id 是 ULID）。

use kb_domain::deck::{Decks, Mark};
use serde::Deserialize;
use serde_json::{json, Value};

use crate::{clock::now, command::*, flashcards};

pub struct ReviewQueue;

#[derive(Deserialize)]
struct Args {
    limit: Option<usize>,
    deck: Option<String>,
}

impl Command for ReviewQueue {
    fn name(&self) -> &'static str {
        "review_queue"
    }

    fn traits(&self) -> Traits {
        Traits { reads_store: true, ..Traits::default() }
    }

    fn schema(&self) -> Value {
        obj(
            "现在该复习的闪卡：到期的卡和还没复习过的新卡，只给标题。",
            &[("limit", integer("到期卡最多几张，可省略")), ("deck", id("只复习这个卡包（含子卡包），可省略"))],
            &[],
        )
    }

    fn plan(&self, cx: &Cx, args: Value) -> Result<Plan, String> {
        let a: Args = parse_args(args)?;
        let s = &cx.settings.recall;
        let decks = Decks::read(cx.snap);
        let set = a.deck.map(|d| flashcards::deck_id(cx.snap, &d)).transpose()?.map(|d| decks.under(d));
        let mine: Vec<_> = flashcards::all(cx, &decks)?
            .into_iter()
            .filter(|c| c.mark == Mark::Card && set.as_ref().is_none_or(|s| c.home.is_some_and(|h| s.contains(&h))))
            .collect();
        let t = now();
        let mut due: Vec<_> = mine.iter().filter_map(|c| c.due.filter(|&d| d <= t).map(|d| (d, c.id))).collect();
        due.sort();
        let fresh: Vec<_> = mine.iter().filter(|c| c.due.is_none()).map(|c| c.id).collect();
        let card = |id| json!({ "node": id, "title": cx.snap.nodes[&id].title });
        Ok(Plan::read(json!({
            "due": due.iter().take(a.limit.unwrap_or(s.queue)).map(|&(_, id)| card(id)).collect::<Vec<_>>(),
            "new": fresh.iter().take(s.new_per_queue).map(|&id| card(id)).collect::<Vec<_>>(),
            "due_total": due.len(),
            "new_total": fresh.len(),
        })))
    }
}
