//! 编辑页上的笔迹（design/editor.md「在页上画」）往返：存下重开还在；改正文时挂点跟着块走、和改字同一次撤销；挂的块删了就认不出（画淡）。

use std::sync::Arc;

use kb_command::{Ctx, Engine};
use kb_domain::{markdown, page_anchor::{self, At, BlockKey, PageAnchor}, Actor, Id, Stroke};
use kb_store::Vault;
use serde_json::{json, Value};

use crate::common;
use common::{remove, temp};

#[test]
fn page_strokes_follow_blocks() {
    let dir = temp("page_ink");
    let e = Engine::new(Arc::new(Vault::open(&dir).unwrap()), kb_command::Settings::load(None).unwrap());
    let ctx = Ctx::new(Actor::User);
    let run = |name: &str, args: Value| e.exec(name, args, &ctx);
    let made = run("create", json!({ "title": "甲", "body": "第一段，有个词。\n\n第二段。\n\n第三段要删掉。" })).unwrap();
    let note: Id = made["id"].as_str().unwrap().parse().unwrap();
    let key = |text: &str| BlockKey { text: text.into(), nth: 0 };
    let draw = |at: At| {
        let page = PageAnchor { note, at, home: [0.0, 40.0] };
        let out = run("draw", json!({ "brush": "pen", "points": [[0.0, 0.0], [30.0, 4.0]], "page": page })).unwrap();
        out["stroke"].as_str().unwrap().parse::<Id>().unwrap()
    };
    let word = draw(At::Text { key: key("第一段，有个词。"), char: 4 });
    let side = draw(At::Margin { key: key("第三段要删掉。"), right: true });
    let page = |e: &Engine, id: Id| e.store().snapshot().strokes[&id].page.clone().unwrap();
    let before = page(&e, word);
    drop(e);

    // 重开：挂点原样读回来，不画进白板（没有 region）。
    let e = Engine::new(Arc::new(Vault::open(&dir).unwrap()), kb_command::Settings::load(None).unwrap());
    let run = |name: &str, args: Value| e.exec(name, args, &ctx);
    assert_eq!(page(&e, word), before);
    assert!(e.store().snapshot().strokes.values().all(|s: &Stroke| s.region == Id(0)));

    // 前面插一段、词前加字、删掉第三段：字上的挂点跟到同一个字，页边那条的块没了。
    let edited = "补一句。\n\n第一段，前面加字有个词。\n\n第二段。";
    let op = run("patch", json!({ "node": note, "body": edited })).unwrap()["op"].clone();
    assert_eq!(page(&e, word).at, At::Text { key: key("第一段，前面加字有个词。"), char: 8 });
    let texts = page_anchor::texts(&markdown::parse(edited));
    assert_eq!(page_anchor::find(&texts, page(&e, word).at.key().unwrap()), Some(1));
    assert_eq!(page_anchor::find(&texts, page(&e, side).at.key().unwrap()), None);

    // 撤销改字：挂点一起回去（同一次操作）。
    run("undo", json!({ "ops": [op] })).unwrap();
    assert_eq!(page(&e, word), before);
    drop(e);
    remove(dir);
}
