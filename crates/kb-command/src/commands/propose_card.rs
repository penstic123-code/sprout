//! propose_card：AI 出一张闪卡，等用户收下（design/recall.md「AI 出的卡」）。
//! 建一篇新笔记：标题 = 问题，正文 = 答案（选择、填空等写法在正文里，kb-domain card.rs），`flashcard: suggested`；status 是 confirmed——是 AI 写的，
//! "AI 还没看过"的草稿不适用，也免得每日整理把它摆上白板。有来源时连一条 `card_of` 到来源笔记。

use kb_domain::{
    deck::{self, Mark},
    prop, Change, Node, Note, Relation, RelationKind, Status,
};
use serde::Deserialize;
use serde_json::{json, Value};

use crate::{command::*, flashcards::*, ids::new_id, notes::node_id};

pub struct ProposeCard;

#[derive(Deserialize)]
struct Args {
    question: String,
    answer: String,
    source: Option<String>,
    deck: Option<String>,
}

impl Command for ProposeCard {
    fn name(&self) -> &'static str {
        "propose_card"
    }

    fn schema(&self) -> Value {
        obj(
            "提议一张闪卡（问题 + 答案），放在卡包上方等用户收下或不要。不要替用户收下。             问答题直接写问题和答案。选择题、填空题写进 answer（正文），question 当标题：             选择题 = 问题一行，下面是列表，对的项前写 (x)，可以多个对，列表后单独一行 ? 再写解析（可省）；             填空题 = 一段话里要挖空的词写成 ==词==；             作答题（用户要自己写下答案）= 问题一行，下一行只写 ??，再下面是参考答案。             一段（空行隔开）一张卡，所以一篇里也可以放几张。",
            &[("question", string("问题或标题，短")), ("answer", string("答案，或按上面写法写的选择题 / 填空题")), ("source", id("出自哪张卡，可省略")), ("deck", id("建议放进的卡包，可省略"))],
            &["question", "answer"],
        )
    }

    fn plan(&self, cx: &Cx, args: Value) -> Result<Plan, String> {
        let a: Args = parse_args(args)?;
        if a.question.trim().is_empty() || a.answer.trim().is_empty() {
            return Err("问题和答案都不能为空".into());
        }
        let to = a.deck.map(|d| deck_id(cx.snap, &d)).transpose()?;
        let source = a.source.map(|s| node_id(cx.snap, &s)).transpose()?;
        let id = new_id();
        let mut props = Vec::new();
        prop::set(&mut props, deck::MARK, Some(Mark::Suggested.raw()));
        prop::set(&mut props, deck::DECK, deck_raw(to));
        let relations = source.map(|s| Relation::new(id, s, RelationKind::Semantic(deck::SOURCE.into()))).into_iter().collect();
        let node = Node { id, kind: kb_domain::node::NOTE.into(), status: Status::Confirmed, title: a.question, body: a.answer, aliases: vec![] };
        Ok(Plan::write(vec![Change::Note { before: None, after: Some(Note { node, relations, props }) }], json!({ "id": id })))
    }
}
