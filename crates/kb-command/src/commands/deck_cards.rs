//! deck_cards（只读）：打开一个卡包时的网格（design/recall.md「卡包命令」）。卡包和它下面各层的卡（一篇笔记可以有几张，kb-domain card.rs），各带所在的包，
//! 页面按包分节；另给待收卡（问题 + 来源笔记）。不写卡包就是未分类。

use std::collections::{HashMap, HashSet};

use kb_domain::{
    board,
    deck::{self, Decks, Mark},
    excerpt, prop, shelf, Id, RelationKind,
};
use chrono::TimeZone;
use serde::Deserialize;
use serde_json::{json, Value};

use crate::{command::*, flashcards};

pub struct DeckCards;

#[derive(Deserialize)]
struct Args {
    deck: Option<String>,
    #[serde(default)]
    sort: Sort,
    /// 只要这段时间里新建的卡（算在本机日历上：今天从本机零点起）；不写就是全部。
    created: Option<Within>,
}

#[derive(Deserialize, Clone, Copy)]
#[serde(rename_all = "snake_case")]
enum Within {
    Today,
    Week,
    Month,
}

impl Within {
    /// 这段时间的起点（Unix 秒）。
    fn since(self, now: i64) -> i64 {
        match self {
            Within::Today => chrono::Local::now().date_naive().and_hms_opt(0, 0, 0).and_then(|n| chrono::Local.from_local_datetime(&n).earliest()).map_or(now - 86_400, |t| t.timestamp()),
            Within::Week => now - 7 * 86_400,
            Within::Month => now - 30 * 86_400,
        }
    }
}

#[derive(Deserialize, Default, PartialEq)]
#[serde(rename_all = "snake_case")]
enum Sort {
    #[default]
    Due,
    Created,
}

/// 无标题来源卡或摘录卡的短摘要（取正文首行清洗后的文字）。
fn snippet_line(body: &str) -> Option<String> {
    let line = body
        .lines()
        .map(|l| l.trim().trim_start_matches(['>', '#', '-', '*', '+']).trim())
        .find(|l| !l.is_empty() && !l.starts_with("!["))?;
    let max_chars = 24;
    let mut out = String::new();
    for (i, ch) in line.chars().enumerate() {
        if i >= max_chars {
            out.push('…');
            break;
        }
        out.push(ch);
    }
    (!out.is_empty()).then_some(out)
}

fn rel_targets<'a>(snap: &'a kb_domain::Snapshot, from: Id, rel_name: &'a str) -> impl Iterator<Item = (Id, &'a kb_domain::Node)> + 'a {
    snap.relations
        .iter()
        .filter(move |r| r.from == from && r.live() && r.kind == RelationKind::Semantic(rel_name.into()))
        .filter_map(|r| {
            let n = snap.nodes.get(&r.to)?;
            (!n.status.retired()).then_some((r.to, n))
        })
}

/// 推算一张未分类闪卡的自动来源栈：`book:<id>` > `source:<id>` > `board:<fid>` / `region:<rid>` > `chat`。
fn card_source(cx: &Cx, id: Id) -> Option<(String, &'static str, String)> {
    let snap = cx.snap;
    let label_of = |n: &kb_domain::Node| -> Option<String> {
        let t = n.title.trim();
        if !t.is_empty() {
            Some(t.to_string())
        } else {
            snippet_line(&n.body)
        }
    };
    if let Some((to, title)) = rel_targets(snap, id, excerpt::RELATION).find_map(|(to, n)| Some((to, label_of(n)?))) {
        return Some((format!("book:{to}"), "book", title));
    }
    // 按摘录出卡：闪卡通过 card_of 指向摘录卡，摘录卡再通过 excerpt_of 指向书卡时，顺二跳追溯到原书。
    if let Some((book_id, title)) = rel_targets(snap, id, deck::SOURCE)
        .flat_map(|(src_id, _)| rel_targets(snap, src_id, excerpt::RELATION))
        .find_map(|(book_id, n)| Some((book_id, label_of(n)?)))
    {
        return Some((format!("book:{book_id}"), "book", title));
    }
    if let Some((to, title)) = rel_targets(snap, id, deck::SOURCE).find_map(|(to, n)| Some((to, label_of(n)?))) {
        return Some((format!("source:{to}"), "note", title));
    }
    if let Some(inst) = board::placed(snap, id).next() {
        if let Some(fid) = inst.parent
            && let Some(n) = snap.instance(fid).and_then(|fi| snap.nodes.get(&fi.node))
            && !n.status.retired()
            && !n.title.trim().is_empty()
        {
            return Some((format!("board:{fid}"), "board", n.title.clone()));
        }
        if let Some(reg) = snap.regions.get(&inst.region)
            && reg.page.is_none()
            && reg.id != shelf::ID
            && reg.name != cx.settings.space.default_board
            && !reg.name.trim().is_empty()
        {
            return Some((format!("region:{}", reg.id), "board", reg.name.clone()));
        }
    }
    if let Some(v) = prop::of(snap, id, "chat_session")
        && !matches!(v, prop::Value::Text(ref t) if t.trim().is_empty())
    {
        return Some(("chat".to_string(), "chat", "AI 对话".to_string()));
    }
    None
}

/// 按首个匹配的来源归组未分类闪卡（去重笔记 id，按张数降序、标题升序）。
fn inbox_sources(cx: &Cx, cards: &[&flashcards::Card]) -> Vec<Value> {
    let mut seen = HashSet::new();
    let mut groups: HashMap<String, (&'static str, String, Vec<Id>)> = HashMap::new();
    for c in cards {
        if !seen.insert(c.id) {
            continue;
        }
        let Some((key, kind, title)) = card_source(cx, c.id) else { continue };
        groups.entry(key).or_insert_with(|| (kind, title, Vec::new())).2.push(c.id);
    }
    let mut list: Vec<(String, &'static str, String, Vec<Id>)> = groups.into_iter().filter(|(_, (_, _, nodes))| !nodes.is_empty()).map(|(k, (kind, title, nodes))| (k, kind, title, nodes)).collect();
    list.sort_by(|a, b| b.3.len().cmp(&a.3.len()).then_with(|| a.2.cmp(&b.2)).then_with(|| a.0.cmp(&b.0)));
    list.into_iter().map(|(key, kind, title, nodes)| json!({ "key": key, "kind": kind, "title": title, "nodes": nodes })).collect()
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
            "一个卡包（含子卡包）里的闪卡：每张给笔记、卡键、题型、问题、所在卡包、状态、下次复习时间，和等收下的 AI 卡。不写 deck 是未分类。",
            &[("deck", id("卡包 id 或名字，可省略")), ("sort", one_of("due 到期先后（默认，新卡最后），created 新建在前", &["due", "created"])), ("created", one_of("只要这段时间新建的卡，可省略", &["today", "week", "month"]))],
            &[],
        )
    }

    fn plan(&self, cx: &Cx, args: Value) -> Result<Plan, String> {
        let a: Args = parse_args(args)?;
        let decks = Decks::read(cx.snap);
        let inbox = a.deck.is_none();
        let set = a.deck.map(|d| flashcards::deck_id(cx.snap, &d)).transpose()?.map(|d| decks.under(d));
        let mut mine: Vec<_> = flashcards::all(cx, &decks)?.into_iter().filter(|c| set.as_ref().map_or(c.home.is_none(), |s| c.home.is_some_and(|h| s.contains(&h)))).collect();
        if let Some(w) = a.created {
            let from = w.since(crate::clock::now());
            mine.retain(|c| (c.id.millis() / 1000) as i64 >= from);
        }
        match a.sort {
            Sort::Due => mine.sort_by_key(|c| (c.due.unwrap_or(i64::MAX), c.id)),
            Sort::Created => mine.sort_by_key(|c| std::cmp::Reverse(c.id)),
        }
        let source = |id| {
            let to = cx.snap.relations.iter().find(|r| r.from == id && r.kind == RelationKind::Semantic(deck::SOURCE.into()))?.to;
            cx.snap.nodes.get(&to).map(|n| json!({ "id": to, "title": n.title }))
        };
        let (cards, suggested): (Vec<_>, Vec<_>) = mine.iter().partition(|c| c.mark == Mark::Card);
        let sources = if inbox { inbox_sources(cx, &cards) } else { Vec::new() };
        Ok(Plan::read(json!({
            "cards": cards.iter().map(|c| json!({ "node": c.id, "card": c.card, "type": c.kind, "question": c.question, "deck": c.home, "state": c.state, "due": c.due })).collect::<Vec<_>>(),
            "suggested": suggested.iter().map(|c| json!({ "node": c.id, "card": c.card, "type": c.kind, "question": c.question, "deck": c.home, "source": source(c.id) })).collect::<Vec<_>>(),
            "sources": sources,
        })))
    }
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;

    use kb_domain::{board, deck, excerpt, prop, Actor, Change, Id, Instance, Operation, Region, RelationKind, Store};
    use serde_json::json;

    use crate::{commands::tests::MemStore, Ctx, Engine, Settings};

    #[test]
    fn inbox_sources_groups_book_excerpts_and_board_placed_cards() {
        let store = Arc::new(MemStore::default());
        let settings = Settings::load(None).unwrap();
        let e = Engine::new(store.clone(), settings.clone());
        let ctx = Ctx::new(Actor::User);

        // 书卡 + 两张摘录闪卡（其中一张有两道题，验证节点去重计数为 2）。
        let book = e.exec("create", json!({ "title": "认知科学导论", "kind": "book" }), &ctx).unwrap()["id"].as_str().unwrap().parse::<Id>().unwrap();
        let ex1 = e.exec("create", json!({ "title": "工作记忆容量", "body": "Q: 第一问\nA: 一\n\nQ: 第二问\nA: 二", "props": "flashcard: true" }), &ctx).unwrap()["id"].as_str().unwrap().parse::<Id>().unwrap();
        let ex2 = e.exec("create", json!({ "title": "组块效应", "props": "flashcard: true" }), &ctx).unwrap()["id"].as_str().unwrap().parse::<Id>().unwrap();

        e.exec("connect", json!({ "from": ex1, "to": book, "type": excerpt::RELATION }), &ctx).unwrap();
        e.exec("connect", json!({ "from": ex2, "to": book, "type": excerpt::RELATION }), &ctx).unwrap();

        // 放在白板子框里的闪卡，以及放在非默认命名区域的闪卡，还有 AI 对话卡。
        let frame_node = e.exec("create", json!({ "title": "项目复盘框", "kind": board::KIND }), &ctx).unwrap()["id"].as_str().unwrap().parse::<Id>().unwrap();
        let b1 = e.exec("create", json!({ "title": "复盘卡一", "props": "flashcard: true" }), &ctx).unwrap()["id"].as_str().unwrap().parse::<Id>().unwrap();
        let r1 = e.exec("create", json!({ "title": "区域卡", "props": "flashcard: true" }), &ctx).unwrap()["id"].as_str().unwrap().parse::<Id>().unwrap();
        let chat = e.exec("create", json!({ "title": "对话卡", "props": "flashcard: true\nchat_session: sess_1" }), &ctx).unwrap()["id"].as_str().unwrap().parse::<Id>().unwrap();

        let main_r = Id(9001);
        let custom_r = Id(9002);
        let frame_inst = Id(9100);
        store
            .apply(Operation {
                id: "test-op".into(),
                actor: Actor::User,
                session: None,
                expected_rev: None,
                undoes: vec![],
                changes: vec![
                    Change::Region { before: None, after: Some(Region { id: main_r, name: settings.space.default_board.clone(), bounds: [0.0; 4], style: None, page: None }) },
                    Change::Region { before: None, after: Some(Region { id: custom_r, name: "英语角".into(), bounds: [0.0; 4], style: None, page: None }) },
                    Change::Instance { before: None, after: Some(Instance { id: frame_inst, node: frame_node, region: main_r, parent: None, pos: [0.0; 2], size: None, style: None, pad: None, z: None }) },
                    Change::Instance { before: None, after: Some(Instance { id: Id(9101), node: b1, region: main_r, parent: Some(frame_inst), pos: [0.0; 2], size: None, style: None, pad: None, z: None }) },
                    Change::Instance { before: None, after: Some(Instance { id: Id(9102), node: r1, region: custom_r, parent: None, pos: [0.0; 2], size: None, style: None, pad: None, z: None }) },
                ],
            })
            .unwrap();

        let snap = store.snapshot();
        assert!(prop::of(&snap, chat, "chat_session").is_some());
        assert_eq!(deck::Decks::read(&snap).home(&snap, ex1), None);
        assert!(RelationKind::Semantic(excerpt::RELATION.into()) == RelationKind::Semantic(excerpt::RELATION.into()));

        let out = e.exec("deck_cards", json!({}), &ctx).unwrap();
        let sources = out["sources"].as_array().unwrap();
        assert_eq!(sources.len(), 4);
        assert_eq!(sources[0]["key"], format!("book:{book}"));
        assert_eq!(sources[0]["kind"], "book");
        assert_eq!(sources[0]["title"], "认知科学导论");
        assert_eq!(sources[0]["nodes"].as_array().unwrap().len(), 2);

        let by_key = |k: &str| sources.iter().find(|s| s["key"] == k).cloned().unwrap();
        assert_eq!(by_key(&format!("board:{frame_inst}"))["kind"], "board");
        assert_eq!(by_key(&format!("board:{frame_inst}"))["title"], "项目复盘框");
        assert_eq!(by_key(&format!("region:{custom_r}"))["kind"], "board");
        assert_eq!(by_key(&format!("region:{custom_r}"))["title"], "英语角");
        assert_eq!(by_key("chat")["kind"], "chat");
        assert_eq!(by_key("chat")["title"], "AI 对话");
    }

    #[test]
    fn inbox_sources_traces_two_hop_excerpt_cards_and_falls_back_to_body_snippet() {
        let store = Arc::new(MemStore::default());
        let settings = Settings::load(None).unwrap();
        let e = Engine::new(store.clone(), settings);
        let ctx = Ctx::new(Actor::User);

        // 1. 闪卡 -> card_of -> 无标题摘录卡 -> excerpt_of -> 原书：二跳归入 book:<书ID>。
        let book = e.exec("create", json!({ "title": "深入理解计算机系统", "kind": "source" }), &ctx).unwrap()["id"].as_str().unwrap().parse::<Id>().unwrap();
        let untitled_excerpt = e.exec("create", json!({ "title": "", "body": "> 局部性原理决定了缓存命中率。\n", "kind": "note" }), &ctx).unwrap()["id"].as_str().unwrap().parse::<Id>().unwrap();
        let card_from_excerpt = e.exec("create", json!({ "title": "什么是空间局部性？", "props": "flashcard: true" }), &ctx).unwrap()["id"].as_str().unwrap().parse::<Id>().unwrap();
        e.exec("connect", json!({ "from": untitled_excerpt, "to": book, "type": excerpt::RELATION }), &ctx).unwrap();
        e.exec("connect", json!({ "from": card_from_excerpt, "to": untitled_excerpt, "type": deck::SOURCE }), &ctx).unwrap();

        // 2. 闪卡 -> card_of -> 无标题普通来源卡：取正文首行短摘要代替空标题。
        let untitled_note = e.exec("create", json!({ "title": "  ", "body": "> 异步消息队列可以削峰填谷\n第二行", "kind": "note" }), &ctx).unwrap()["id"].as_str().unwrap().parse::<Id>().unwrap();
        let card_from_note = e.exec("create", json!({ "title": "消息队列的作用", "props": "flashcard: true" }), &ctx).unwrap()["id"].as_str().unwrap().parse::<Id>().unwrap();
        e.exec("connect", json!({ "from": card_from_note, "to": untitled_note, "type": deck::SOURCE }), &ctx).unwrap();

        let out = e.exec("deck_cards", json!({}), &ctx).unwrap();
        let sources = out["sources"].as_array().unwrap();
        let book_src = sources.iter().find(|s| s["key"] == format!("book:{book}")).expect("应追溯到原书叠");
        assert_eq!(book_src["kind"], "book");
        assert_eq!(book_src["title"], "深入理解计算机系统");
        assert_eq!(book_src["nodes"], json!([card_from_excerpt.to_string()]));

        let note_src = sources.iter().find(|s| s["key"] == format!("source:{untitled_note}")).expect("应产出无标题来源卡的摘要叠");
        assert_eq!(note_src["kind"], "note");
        assert_eq!(note_src["title"], "异步消息队列可以削峰填谷");
    }
}
