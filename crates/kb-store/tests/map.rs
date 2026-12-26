//! M9 多张地图（design/map.md 第 9 节）：`map` 命令移出（带 M4 传送门）/收回/新建/撤销、`map_state` 持久化、`keep` 与 `excerpt` 上架子框。

mod common;

use std::sync::Arc;

use common::*;
use kb_command::{Ctx, Engine, Settings};
use kb_domain::{Actor, Change, Id, MapView, Region, Store, board, portal, shelf};
use kb_store::Vault;
use serde_json::{Value, json};

fn engine(dir: &std::path::Path) -> (Arc<Vault>, Engine) {
    let v = Arc::new(Vault::open(dir).unwrap());
    (v.clone(), Engine::new(v, Settings::load(None).unwrap()))
}

fn id(v: &Value, key: &str) -> Id {
    v[key].as_str().unwrap().parse().unwrap()
}

#[test]
fn map_out_with_portal_undo_and_back_in() {
    let dir = temp("map_cmd");
    let (vault, e) = engine(&dir);
    let cli = Ctx::new(Actor::Cli);

    let main_reg = Region { id: Id(9001), name: "main".into(), bounds: [0.0, 0.0, 800.0, 600.0], style: None, page: None };
    vault.apply(op("r", vec![Change::Region { before: None, after: Some(main_reg) }])).unwrap();

    // 在主地图建一个区域框 + 里面放一张子卡。
    let hub = id(&e.exec("create", json!({ "title": "工作", "kind": "group" }), &cli).unwrap(), "id");
    let frame = id(&e.exec("place", json!({ "node": hub, "region": "main", "pos": [120.0, 80.0] }), &cli).unwrap(), "instance");
    let card = id(&e.exec("create", json!({ "title": "周报" }), &cli).unwrap(), "id");
    let card_inst = id(&e.exec("place", json!({ "node": card, "parent": frame, "pos": [10.0, 20.0] }), &cli).unwrap(), "instance");

    // 1. 移出成单独地图（out = true）：搬到架子根、kind 变 map、原位放 M4 火车传送门、不列在收集盒。
    let out = e.exec("map", json!({ "frame": frame, "out": true }), &cli).unwrap();
    let portal_id = id(&out, "portal");
    {
        let s = vault.snapshot();
        let f = s.instance(frame).unwrap();
        let c = s.instance(card_inst).unwrap();
        assert_eq!(f.region, shelf::ID);
        assert_eq!(f.parent, None);
        assert_eq!(c.region, shelf::ID);
        assert_eq!(c.parent, Some(frame));
        assert_eq!(s.nodes[&hub].kind, board::MAP);
        assert_eq!(board::map_of(&s, f), Some(frame));
        assert_eq!(board::map_of(&s, c), Some(frame));

        let comp = &s.components[&portal_id];
        assert_eq!(comp.kind, portal::KIND);
        assert_eq!(comp.region, Id(9001));
        assert_eq!(comp.pos, [120.0, 80.0]);
        let p: portal::Portal = serde_json::from_str(&comp.data).unwrap();
        assert_eq!(p.to, frame);
        assert_eq!(p.look, portal::default_look(true));

        let inbox = e.exec("inbox", json!({}), &cli).unwrap();
        let boards = inbox["boards"].as_array().unwrap();
        assert!(boards.iter().all(|b| b["frame"].as_str() != Some(&frame.to_string())), "独立地图不应列在收集盒");
    }

    // 2. 一次撤销：框与子卡回到主地图、kind 变回 group、传送门消失。
    e.exec("undo", json!({ "ops": [out["op"]] }), &cli).unwrap();
    {
        let s = vault.snapshot();
        let f = s.instance(frame).unwrap();
        let c = s.instance(card_inst).unwrap();
        assert_eq!(f.region, Id(9001));
        assert_eq!(c.region, Id(9001));
        assert_eq!(s.nodes[&hub].kind, board::KIND);
        assert_eq!(board::map_of(&s, f), None);
        assert!(!s.components.contains_key(&portal_id));
    }

    // 3. 再次移出，再收回当区域（out = false）。
    e.exec("map", json!({ "frame": frame, "out": true }), &cli).unwrap();
    e.exec("map", json!({ "frame": frame, "out": false }), &cli).unwrap();
    {
        let s = vault.snapshot();
        let f = s.instance(frame).unwrap();
        let c = s.instance(card_inst).unwrap();
        assert_eq!(f.region, Id(9001));
        assert_eq!(c.region, Id(9001));
        assert_eq!(s.nodes[&hub].kind, board::KIND);
        assert_eq!(board::map_of(&s, f), None);
    }

    // 4. 新建一张空白独立地图（new = true）。
    let created = e.exec("map", json!({ "new": true, "title": "生活" }), &cli).unwrap();
    let new_frame = id(&created, "frame");
    let new_node = id(&created, "node");
    let s = vault.snapshot();
    assert_eq!(s.nodes[&new_node].kind, board::MAP);
    assert_eq!(s.nodes[&new_node].title, "生活");
    assert_eq!(board::map_of(&s, s.instance(new_frame).unwrap()), Some(new_frame));
}

#[test]
fn map_state_persists_across_reopen() {
    let dir = temp("map_state");
    let mv = MapView { map: "main".into(), x: 42.5, y: -18.0, zoom: 1.5, at: 1_700_000_000, ord: 0 };
    {
        let vault = Vault::open(&dir).unwrap();
        assert_eq!(vault.map_view("main").unwrap(), None);
        vault.set_map_view(&mv).unwrap();
        assert_eq!(vault.map_view("main").unwrap(), Some(mv.clone()));
    }
    let vault = Vault::open(&dir).unwrap();
    assert_eq!(vault.map_views().unwrap(), vec![mv]);
}

#[test]
fn keep_and_excerpt_go_to_shelf_group_frames() {
    let dir = temp("shelf_frames");
    let (vault, e) = engine(&dir);
    let cli = Ctx::new(Actor::Cli);

    // keep(to = board)：在架子根新建 group 框，不新建 Region。
    let kept = e
        .exec("keep", json!({ "to": "board", "name": "对话整理", "turns": [{ "ask": "问一", "answer": "答一" }, { "ask": "问二", "answer": "答二" }] }), &cli)
        .unwrap();
    let keep_frame = id(&kept, "frame");
    {
        let s = vault.snapshot();
        assert_eq!(s.regions.len(), 1, "只有架子区域，不另建普通 Region");
        assert!(s.regions.contains_key(&shelf::ID));
        let f = s.instance(keep_frame).unwrap();
        assert_eq!(f.region, shelf::ID);
        assert_eq!(f.parent, None);
        assert_eq!(s.nodes[&f.node].kind, board::KIND);
        let kids: Vec<_> = s.instances.iter().filter(|i| i.parent == Some(keep_frame)).collect();
        assert_eq!(kids.len(), 2);
        let inbox = e.exec("inbox", json!({}), &cli).unwrap();
        assert!(inbox["boards"].as_array().unwrap().iter().any(|b| b["frame"].as_str() == Some(&keep_frame.to_string())));
    }

    // excerpt(board = 书名)：新建架子根 group 框，第二次摘录同一本书落进同一个架子框。
    let book = id(&e.exec("create", json!({ "title": "设计心理学", "kind": "source" }), &cli).unwrap(), "id");
    let ex1 = e.exec("excerpt", json!({ "book": book, "page": 1, "text": "第一段", "board": "设计心理学" }), &cli).unwrap();
    let ex2 = e.exec("excerpt", json!({ "book": book, "page": 2, "text": "第二段", "board": "设计心理学" }), &cli).unwrap();
    let book_frame = id(&ex1, "frame");
    assert_eq!(id(&ex2, "frame"), book_frame, "同一本书的摘录应复用同一个架子读书白板框");
    let s = vault.snapshot();
    assert_eq!(s.regions.len(), 1, "读书白板不另建普通 Region");
    assert_eq!(board::book_frame(&s, book), Some(book_frame));
    let kids: Vec<_> = s.instances.iter().filter(|i| i.parent == Some(book_frame)).collect();
    assert_eq!(kids.len(), 2);
}

/// `map_set`：独立地图和主地图同一个入口改名 / 换底纹，一次撤销；主地图第一次改才建名片，撤销后名片也没了。
#[test]
fn map_set_renames_and_restyles_every_map_with_one_undo() {
    let dir = temp("map_set");
    let (vault, e) = engine(&dir);
    let cli = Ctx::new(Actor::Cli);
    let snap = || vault.snapshot();

    let made = e.exec("map", json!({ "new": true }), &cli).unwrap();
    let frame = id(&made, "frame");
    let title_of = |i: Id| snap().nodes[&snap().instance(i).unwrap().node].title.clone();

    let out = e.exec("map_set", json!({ "frame": frame, "title": "工作", "look": "grid" }), &cli).unwrap();
    assert_eq!(title_of(frame), "工作");
    assert_eq!(snap().instance(frame).unwrap().style.as_deref(), Some("frame = \"grid\""));
    e.exec("undo", json!({ "ops": [out["op"]] }), &cli).unwrap();
    assert_eq!((title_of(frame).as_str(), snap().instance(frame).unwrap().style.clone()), ("新地图", None));

    assert!(board::main_hub(&snap()).is_none());
    let out = e.exec("map_set", json!({ "title": "家", "look": "cork" }), &cli).unwrap();
    let now = snap();
    let hub = board::main_hub(&now).expect("第一次改才建名片");
    assert_eq!((title_of(hub.id).as_str(), hub.style.as_deref()), ("家", Some("frame = \"cork\"")));
    e.exec("undo", json!({ "ops": [out["op"]] }), &cli).unwrap();
    assert!(board::main_hub(&snap()).is_none(), "撤销后名片也回到没有");
}

#[test]
fn reading_boards_survive_same_titles_undo_reopen_and_moving_to_the_map() {
    let dir = temp("reading_boards");
    let cli = Ctx::new(Actor::Cli);
    let excerpt = |e: &Engine, source: Id, target: &str| {
        e.exec("excerpt", json!({ "book": source, "page": 1, "text": "一段原文", "board": target }), &cli).unwrap()
    };
    let (a, b, first, second, hub) = {
        let (vault, e) = engine(&dir);
        let create = || id(&e.exec("create", json!({ "title": "同名", "kind": "source" }), &cli).unwrap(), "id");
        let (a, b) = (create(), create());
        let first = id(&excerpt(&e, a, ""), "frame");
        let other = excerpt(&e, b, "本书白板");
        assert_ne!(id(&other, "frame"), first);
        e.exec("undo", json!({ "ops": [other["op"]] }), &cli).unwrap();
        assert_eq!(board::book_frame(&vault.snapshot(), b), None);
        assert_eq!(board::book_frame(&vault.snapshot(), a), Some(first));
        let second = id(&excerpt(&e, b, ""), "frame");
        let hub = vault.snapshot().instance(first).unwrap().node;
        e.exec("patch", json!({ "node": hub, "title": "改过的白板名" }), &cli).unwrap();
        // 明确选另一块板时仍照办。它不改变两本书各自的默认白板。
        assert_eq!(id(&excerpt(&e, b, &first.to_string()), "frame"), first);
        let mut old = (*vault.snapshot()).clone();
        old.props.remove(&hub);
        assert_eq!(board::book_frame(&old, a), None, "混有多本书的旧白板不按第一条摘录认领");
        assert_eq!(board::book_frame(&old, b), Some(second));
        (a, b, first, second, hub)
    };
    let (vault, e) = engine(&dir);
    let snap = vault.snapshot();
    assert!(kb_domain::prop::internal(board::READING_BOOK));
    assert_eq!(board::book_frame(&snap, a), Some(first));
    assert_eq!(board::book_frame(&snap, b), Some(second));
    let inbox = e.exec("inbox", json!({}), &cli).unwrap();
    for (frame, book) in [(first, a), (second, b)] {
        let entry = inbox["boards"].as_array().unwrap().iter().find(|item| item["frame"] == json!(frame)).unwrap();
        assert_eq!(id(entry, "book"), book);
    }
    let mut empty = (*snap).clone();
    empty.instances.retain(|i| i.node == hub);
    assert_eq!(board::book_frame(&empty, a), Some(first), "清空摘录后仍能找到改过名的白板");
    let card = e.exec("new_card", json!({ "title": "主图笔记", "pos": [900.0, 0.0] }), &cli).unwrap();
    let main = vault.snapshot().instance(id(&card["results"][1], "instance")).unwrap().region;
    e.exec("move", json!({ "instance": first, "region": main, "pos": [0.0, 0.0] }), &cli).unwrap();
    let next = excerpt(&e, a, "");
    assert_eq!((id(&next, "frame"), id(&next, "region")), (first, main));
    assert_eq!(id(&excerpt(&e, b, "同名"), "frame"), second);
}
