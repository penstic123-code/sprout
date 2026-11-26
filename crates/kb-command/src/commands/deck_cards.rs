//! deck_cards（只读）：打开一个卡包时的网格（design/recall.md「卡包命令」）。卡包和它下面各层的卡（一篇笔记可以有几张，kb-domain card.rs），各带所在的包，
//! 页面按包分节；另给待收卡（问题 + 来源笔记）。不写卡包就是收集盒。

use kb_domain::{
    deck::{self, Decks, Mark},
    RelationKind,
};
use serde::Deserialize;
use serde_json::{json, Value};

use crate::{command::*, flashcards};

pub struct DeckCards;

#[derive(Deserialize)]
struct Args {
    deck: Option<String>,
    #[serde(default)]
    sort: Sort,
}

#[derive(Deserialize, Default, PartialEq)]
#[serde(rename_all = "snake_case")]
enum Sort {
    #[default]
    Due,
    Created,
}

impl Command for DeckCards {
    fn name(&self) -> &'static str {
        "deck_cards"
    }

    fn traits(&self) -> Traits {
        Traits { reads_store: true, ..Traits::default() }
    }

    fn schema(&self) -> Value {
        obj(
            "一个卡包（含子卡包）里的闪卡：每张给笔记、卡键、题型、问题、所在卡包、状态、下次复习时间，和等收下的 AI 卡。不写 deck 是收集盒。",
            &[("deck", id("卡包 id 或名字，可省略")), ("sort", one_of("due 到期先后（默认，新卡最后），created 新建在前", &["due", "created"]))],
            &[],
        )
    }

    fn plan(&self, cx: &Cx, args: Value) -> Result<Plan, String> {
        let a: Args = parse_args(args)?;
        let decks = Decks::read(cx.snap);
        let set = a.deck.map(|d| flashcards::deck_id(cx.snap, &d)).transpose()?.map(|d| decks.under(d));
        let mut mine: Vec<_> = flashcards::all(cx, &decks)?.into_iter().filter(|c| set.as_ref().map_or(c.home.is_none(), |s| c.home.is_some_and(|h| s.contains(&h)))).collect();
        match a.sort {
            Sort::Due => mine.sort_by_key(|c| (c.due.unwrap_or(i64::MAX), c.id)),
            Sort::Created => mine.sort_by_key(|c| std::cmp::Reverse(c.id)),
        }
        let source = |id| {
            let to = cx.snap.relations.iter().find(|r| r.from == id && r.kind == RelationKind::Semantic(deck::SOURCE.into()))?.to;
            cx.snap.nodes.get(&to).map(|n| json!({ "id": to, "title": n.title }))
        };
        let (cards, suggested): (Vec<_>, Vec<_>) = mine.iter().partition(|c| c.mark == Mark::Card);
        Ok(Plan::read(json!({
            "cards": cards.iter().map(|c| json!({ "node": c.id, "card": c.card, "type": c.kind, "question": c.question, "deck": c.home, "state": c.state, "due": c.due })).collect::<Vec<_>>(),
            "suggested": suggested.iter().map(|c| json!({ "node": c.id, "card": c.card, "type": c.kind, "question": c.question, "deck": c.home, "source": source(c.id) })).collect::<Vec<_>>(),
        })))
    }
}
