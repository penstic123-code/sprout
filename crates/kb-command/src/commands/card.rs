//! card（只读）：揭开一张闪卡时要的全部内容——题型、问题、答案、选项（带对错）、填空的空（design/recall.md「题型和闪卡写法」）。
//! 怎么从正文认卡只在 kb-domain card.rs；这里只按键找出那张卡、摆成 JSON。

use serde::Deserialize;
use serde_json::{json, Value};

use crate::{command::*, flashcards};

pub struct CardCmd;

#[derive(Deserialize)]
struct Args {
    node: String,
    #[serde(default)]
    card: String,
}

impl Command for CardCmd {
    fn name(&self) -> &'static str {
        "card"
    }

    fn schema(&self) -> Value {
        obj(
            "读一张闪卡：题型（qa 问答 / write 作答 / choice 选择 / cloze 填空）、问题、答案、选项和对错、填空的空。",
            &[("node", id("闪卡笔记 id 或标题")), ("card", string("笔记里的哪张卡（review_queue / deck_cards 给的 card）；整篇一张卡时省略"))],
            &["node"],
        )
    }

    fn plan(&self, cx: &Cx, args: Value) -> Result<Plan, String> {
        let a: Args = parse_args(args)?;
        let (node, _) = flashcards::card_id(cx.snap, &a.node)?;
        let c = flashcards::find_card(cx.snap, node, &a.card)?;
        Ok(Plan::read(json!({
            "node": node, "card": c.key, "type": c.kind, "question": c.question, "answer": c.answer, "options": c.options, "blanks": c.blanks,
        })))
    }
}
