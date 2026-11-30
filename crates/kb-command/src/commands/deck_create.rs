//! deck_create：建一个卡包（design/recall.md「卡包」）。卡包是一篇 `kind: deck` 的笔记，颜色、上一层都是它的属性。
//! 顶层卡包不写颜色时取可选色里第一个还没被顶层卡包用掉的；子卡包不写颜色，显示时跟上层走。

use kb_domain::{
    deck::{self, Decks},
    prop, Change, Node, Note, Status,
};
use serde::Deserialize;
use serde_json::{json, Value};

use crate::{command::*, flashcards::*, ids::new_id};

pub struct DeckCreate;

#[derive(Deserialize)]
struct Args {
    title: String,
    color: Option<String>,
    parent: Option<String>,
}

impl Command for DeckCreate {
    fn name(&self) -> &'static str {
        "deck_create"
    }

    fn schema(&self) -> Value {
        obj(
            "建一个闪卡卡包。写 parent 是建在那个卡包下面的子卡包（卡包最多两层）。返回新卡包的 id。",
            &[("title", string("卡包名")), ("color", string("颜色名，只能是设置里卡包可选的颜色；顶层不写自动挑一个，子卡包不写就跟上层")), ("parent", id("上一层卡包的 id 或名字，可省略"))],
            &["title"],
        )
    }

    fn plan(&self, cx: &Cx, args: Value) -> Result<Plan, String> {
        let a: Args = parse_args(args)?;
        if a.title.trim().is_empty() {
            return Err("卡包名不能为空".into());
        }
        check_color(cx, a.color.as_deref())?;
        let parent = a.parent.map(|p| deck_id(cx.snap, &p)).transpose()?;
        let decks = Decks::read(cx.snap);
        decks.check_nest(None, parent)?;
        let colors = &cx.settings.recall.deck_colors;
        let color = a.color.or_else(|| {
            let used: Vec<&str> = decks.list.iter().filter(|d| d.parent.is_none()).filter_map(|d| d.color.as_deref()).collect();
            parent.is_none().then(|| colors.iter().find(|c| !used.contains(&c.as_str())).or(colors.first()).cloned()).flatten()
        });
        let mut props = Vec::new();
        prop::set(&mut props, prop::COLOR, color.map(|c| prop::text_raw(&c)));
        prop::set(&mut props, deck::DECK, deck_raw(parent));
        let id = new_id();
        let node = Node { id, kind: deck::KIND.into(), status: Status::Confirmed, title: a.title, body: String::new(), aliases: vec![] };
        Ok(Plan::write(vec![Change::Note { before: None, after: Some(Note { node, relations: vec![], props }) }], json!({ "id": id })))
    }
}
