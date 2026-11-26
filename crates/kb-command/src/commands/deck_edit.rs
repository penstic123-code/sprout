//! deck_edit：卡包改名、换色（design/recall.md「卡包」）。改名就是 `patch` 改标题（文件改名、双链跟着改），不另写一套。

use kb_domain::{deck, prop};
use serde::Deserialize;
use serde_json::{json, Value};

use crate::{command::*, flashcards::*};

use super::patch::Patch;

pub struct DeckEdit;

#[derive(Deserialize)]
struct Args {
    deck: String,
    title: Option<String>,
    color: Option<String>,
}

impl Command for DeckEdit {
    fn name(&self) -> &'static str {
        "deck_edit"
    }

    fn schema(&self) -> Value {
        obj(
            "给闪卡卡包改名或换颜色。",
            &[("deck", id("卡包 id 或名字")), ("title", string("新名字，可省略")), ("color", string("新颜色名，只能是设置里卡包可选的颜色，可省略"))],
            &["deck"],
        )
    }

    fn plan(&self, cx: &Cx, args: Value) -> Result<Plan, String> {
        let a: Args = parse_args(args)?;
        let id = deck_id(cx.snap, &a.deck)?;
        check_color(cx, a.color.as_deref())?;
        let mut changes = match a.title {
            Some(t) => Patch.plan(cx, json!({ "node": id.to_string(), "title": t }))?.changes,
            None => Vec::new(),
        };
        if let Some(c) = a.color {
            edit_props(cx.snap, &mut changes, id, |p| prop::set(p, deck::COLOR, Some(prop::text_raw(&c))));
        }
        Ok(Plan::write(changes, json!({ "deck": id })))
    }
}
