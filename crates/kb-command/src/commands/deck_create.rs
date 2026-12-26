//! deck_create：建一个卡包（design/recall.md「卡包」）。卡包是一篇 `kind: deck` 的笔记，颜色、上一层都是它的属性。
//! 顶层卡包不写颜色时取可选色里第一个还没被顶层卡包用掉的；子卡包不写颜色，显示时跟上层走。

use std::collections::HashSet;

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
    #[serde(default)]
    cards: Vec<String>,
}

impl Command for DeckCreate {
    fn name(&self) -> &'static str {
        "deck_create"
    }

    fn schema(&self) -> Value {
        obj(
            "建一个闪卡卡包。写 parent 是建在那个卡包下面的子卡包（层数不限）；写 cards 建完同时把这些闪卡放进去。返回新卡包的 id。",
            &[
                ("title", string("卡包名")),
                ("color", string("颜色名，只能是设置里卡包可选的颜色；顶层不写自动挑一个，子卡包不写就跟上层")),
                ("parent", id("上一层卡包的 id 或名字，可省略")),
                ("cards", ids("建完同时放进来的闪卡 id 或标题，可省略")),
            ],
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
        let mut changes = vec![Change::Note { before: None, after: Some(Note { node, relations: vec![], props }) }];
        let mut seen = HashSet::new();
        for c in &a.cards {
            let (cid, _) = card_id(cx.snap, c)?;
            if seen.insert(cid) {
                edit_props(cx.snap, &mut changes, cid, |p| prop::set(p, deck::DECK, deck_raw(Some(id))));
            }
        }
        Ok(Plan::write(changes, json!({ "id": id })))
    }
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;

    use kb_domain::{deck, prop, Actor, Id, Store};
    use serde_json::json;

    use crate::{commands::tests::MemStore, Ctx, Engine, Settings};

    #[test]
    fn deck_create_with_cards_top_level_and_nested_in_one_atomic_plan() {
        let store = Arc::new(MemStore::default());
        let e = Engine::new(store.clone(), Settings::load(None).unwrap());
        let ctx = Ctx::new(Actor::User);

        // 先建两张闪卡（处于未分类）和两张用于子卡包的闪卡。
        let c1: Id = e.exec("create", json!({ "title": "问题一", "props": "flashcard: true" }), &ctx).unwrap()["id"].as_str().unwrap().parse().unwrap();
        let c2: Id = e.exec("create", json!({ "title": "问题二", "props": "flashcard: true" }), &ctx).unwrap()["id"].as_str().unwrap().parse().unwrap();
        let c3: Id = e.exec("create", json!({ "title": "问题三", "props": "flashcard: true" }), &ctx).unwrap()["id"].as_str().unwrap().parse().unwrap();

        // 1. 顶层建包并一次装入 c1、c2（传入重复 id 也能去重）。
        let top = e.exec("deck_create", json!({ "title": "顶层包", "cards": [c1, c2, c1] }), &ctx).unwrap();
        let top_id: Id = top["id"].as_str().unwrap().parse().unwrap();
        let top_op = top["op"].as_str().unwrap().to_string();

        let snap = store.snapshot();
        let decks = deck::Decks::read(&snap);
        assert_eq!(decks.home(&snap, c1), Some(top_id));
        assert_eq!(decks.home(&snap, c2), Some(top_id));
        assert_eq!(decks.home(&snap, c3), None);

        // 2. 在顶层包下面原子建子卡包并同时装入 c3。
        let sub = e.exec("deck_create", json!({ "title": "子卡包", "parent": top_id, "cards": [c3] }), &ctx).unwrap();
        let sub_id: Id = sub["id"].as_str().unwrap().parse().unwrap();
        let sub_op = sub["op"].as_str().unwrap().to_string();

        let snap = store.snapshot();
        let decks = deck::Decks::read(&snap);
        assert_eq!(decks.get(sub_id).and_then(|d| d.parent), Some(top_id));
        assert_eq!(decks.home(&snap, c3), Some(sub_id));
        assert!(prop::of(&snap, sub_id, prop::COLOR).is_none());

        // 一步撤回子卡包，c3 回到未分类且子卡包消失。
        e.exec("undo", json!({ "ops": [sub_op] }), &ctx).unwrap();
        let snap = store.snapshot();
        let decks = deck::Decks::read(&snap);
        assert!(decks.get(sub_id).is_none());
        assert_eq!(decks.home(&snap, c3), None);

        // 一步撤回顶层包，c1、c2 一起回到未分类。
        e.exec("undo", json!({ "ops": [top_op] }), &ctx).unwrap();
        let snap = store.snapshot();
        let decks = deck::Decks::read(&snap);
        assert!(decks.get(top_id).is_none());
        assert_eq!(decks.home(&snap, c1), None);
        assert_eq!(decks.home(&snap, c2), None);
    }
}
