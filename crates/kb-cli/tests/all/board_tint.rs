//! 子白板自己的颜色（board_tint.rs）：嵌进框里的框取一个外面和兄弟没用过的色，主人挑的色不动，旧库补一遍只补一次。

use std::{path::Path, sync::Arc};

use kb_command::{Ctx, Engine};
use kb_domain::{Actor, Snapshot};
use kb_store::Vault;
use serde_json::{json, Value};

use crate::common::temp;

fn engine(dir: &Path) -> Engine {
    Engine::new(Arc::new(Vault::open(dir).unwrap()), kb_command::Settings::load(None).unwrap())
}

fn frame(e: &Engine, into: Option<&str>, at: [f64; 2]) -> String {
    let mut args = json!({ "at": at });
    if let Some(i) = into {
        args["into"] = json!(i);
        args["here"] = json!(i);
    }
    e.exec("new_frame", args, &Ctx::new(Actor::Cli)).unwrap()["results"][1]["instance"].as_str().unwrap().to_string()
}

fn paint(e: &Engine, inst: &str, tint: Option<&str>) {
    let args = json!({ "target": inst, "style": tint.map(|t| format!("tint = \"{t}\"")) });
    e.exec("style", args, &Ctx::new(Actor::Cli)).unwrap();
}

fn tint_of(s: &Snapshot, inst: &str) -> Option<String> {
    let style = s.instances.iter().find(|i| i.id.to_string() == inst)?.style.as_deref()?;
    style.parse::<toml::Table>().ok()?.get("tint")?.as_str().map(String::from)
}

/// 外面是 coral 的框里连建三块子白板：都有自己的色，都不是 coral，彼此也不同（色板够七种）。
#[test]
fn nested_boards_get_their_own_colours() {
    let dir = temp("board_tint_new");
    let e = engine(&dir);
    let outer = frame(&e, None, [0.0, 0.0]);
    paint(&e, &outer, Some("coral"));
    let subs: Vec<String> = (0..3).map(|k| frame(&e, Some(&outer), [100.0 * k as f64, 0.0])).collect();
    let s = e.store().snapshot();
    let tints: Vec<_> = subs.iter().map(|i| tint_of(&s, i).expect("子白板有自己的色")).collect();
    assert!(tints.iter().all(|t| t != "coral"), "不取外面的色：{tints:?}");
    assert_eq!(tints.iter().collect::<std::collections::HashSet<_>>().len(), 3, "兄弟的色不同：{tints:?}");
}

/// 主人给框挑的色，搬进色相同的框里也不改；根空间的框不上色。
#[test]
fn an_explicit_tint_is_never_overwritten() {
    let dir = temp("board_tint_own");
    let e = engine(&dir);
    let outer = frame(&e, None, [0.0, 0.0]);
    paint(&e, &outer, Some("coral"));
    let mine = frame(&e, None, [900.0, 0.0]);
    assert_eq!(tint_of(&e.store().snapshot(), &mine), None, "根空间的框不取色");
    paint(&e, &mine, Some("coral"));
    e.exec("move", json!({ "instance": mine, "pos": [0.0, 0.0], "parent": outer }), &Ctx::new(Actor::Cli)).unwrap();
    assert_eq!(tint_of(&e.store().snapshot(), &mine).as_deref(), Some("coral"), "主人挑的留着");
}

/// 拖进别的框的、没有自己色的框取一个色。
#[test]
fn a_board_dragged_inside_gets_a_colour() {
    let dir = temp("board_tint_drag");
    let e = engine(&dir);
    let outer = frame(&e, None, [0.0, 0.0]);
    paint(&e, &outer, Some("coral"));
    let loose = frame(&e, None, [900.0, 0.0]);
    e.exec("move", json!({ "instance": loose, "pos": [0.0, 0.0], "parent": outer }), &Ctx::new(Actor::Cli)).unwrap();
    let t = tint_of(&e.store().snapshot(), &loose).expect("有了自己的色");
    assert_ne!(t, "coral");
}

/// 旧库补色：没有自己色的子白板各得一个，主人挑的不动，再补一遍什么都不写。
#[test]
fn backfill_assigns_once_and_keeps_user_picks() {
    let dir = temp("board_tint_backfill");
    let e = engine(&dir);
    let outer = frame(&e, None, [0.0, 0.0]);
    paint(&e, &outer, Some("coral"));
    let subs: Vec<String> = (0..3).map(|k| frame(&e, Some(&outer), [100.0 * k as f64, 0.0])).collect();
    // 还原成旧库的样子：前两块没有色，第三块是主人挑的。
    paint(&e, &subs[0], None);
    paint(&e, &subs[1], None);
    paint(&e, &subs[2], Some("sky"));
    let done: Value = e.exec("tint_boards", json!({}), &Ctx::new(Actor::User)).unwrap();
    assert!(done.get("op").is_some());
    let s = e.store().snapshot();
    let (a, b) = (tint_of(&s, &subs[0]).unwrap(), tint_of(&s, &subs[1]).unwrap());
    assert!(a != "coral" && b != "coral" && a != b && a != "sky" && b != "sky", "{a} {b}");
    assert_eq!(tint_of(&s, &subs[2]).as_deref(), Some("sky"));
    assert!(e.exec("tint_boards", json!({}), &Ctx::new(Actor::User)).unwrap().get("op").is_none(), "第二遍没有要补的");
}
