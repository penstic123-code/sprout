//! review_queue：现在该复习哪些卡（只读，roadmap P12，design/recall.md）。一篇笔记可以有几张卡（kb-domain card.rs），每张给笔记、卡键、题型和问题；揭开时用 `card` 取答案。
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
    /// true 且未指定 deck 时，只返回未归类（无卡包）的闪卡。
    #[serde(default)]
    inbox: bool,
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
            "现在该复习的闪卡：到期的卡和还没复习过的新卡，每张给笔记、卡键、题型和问题（答案用 card 取）。",
            &[("limit", integer("到期卡最多几张，可省略")), ("deck", id("只复习这个卡包（含子卡包），可省略")), ("inbox", boolean("true 且未写 deck 时只复习未分类闪卡"))],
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
            .filter(|c| {
                c.mark == Mark::Card
                    && match &set {
                        Some(s) => c.home.is_some_and(|h| s.contains(&h)),
                        None if a.inbox => c.home.is_none(),
                        None => true,
                    }
            })
            .collect();
        let t = now();
        let mut due: Vec<_> = mine.iter().filter_map(|c| c.due.filter(|&d| d <= t).map(|d| (d, c))).collect();
        due.sort_by_key(|&(d, c)| (d, c.id));
        let fresh: Vec<_> = mine.iter().filter(|c| c.due.is_none()).collect();
        let card = |c: &flashcards::Card| json!({ "node": c.id, "card": c.card, "type": c.kind, "question": c.question });
        Ok(Plan::read(json!({
            "due": due.iter().take(a.limit.unwrap_or(s.queue)).map(|&(_, c)| card(c)).collect::<Vec<_>>(),
            "new": fresh.iter().take(s.new_per_queue).map(|c| card(c)).collect::<Vec<_>>(),
            "due_total": due.len(),
            "new_total": fresh.len(),
        })))
    }
}
