//! 属性（design/properties.md）：set_property 写进文件、重开读回、别的改动不丢属性、撤销还原；"今天"查询。
//! 放在 kb-cli 里是因为只有这里同时接着命令层和存储。

use std::sync::Arc;

use kb_command::{Ctx, Engine};
use kb_domain::Actor;
use kb_store::Vault;
use serde_json::{json, Value};

use crate::common;
use common::{remove, temp};

fn open(dir: &std::path::Path) -> Engine {
    Engine::new(Arc::new(Vault::open(dir).unwrap()), kb_command::Settings::load(None).unwrap())
}

#[test]
fn property_round_trip_and_undo() {
    let dir = temp("props");
    let e = open(&dir);
    let ctx = Ctx::new(Actor::Ai);
    let run = |e: &Engine, name: &str, args: Value| e.exec(name, args, &ctx).unwrap();
    run(&e, "create", json!({ "title": "交房租" }));
    run(&e, "create", json!({ "title": "读书" }));
    let due = run(&e, "set_property", json!({ "node": "交房租", "key": "due", "value": "2026-11-20" }));
    let tags = run(&e, "set_property", json!({ "node": "交房租", "key": "tags", "items": ["生活", "钱"] }));
    run(&e, "set_property", json!({ "node": "读书", "key": "due", "value": "2026-12-01" }));
    // 别的命令改这张卡（改名）不能丢属性。
    let renamed = run(&e, "patch", json!({ "node": "交房租", "title": "交房租了" }));
    assert!(e.exec("set_property", json!({ "node": "读书", "key": "title", "value": "x" }), &ctx).is_err());

    let today = |e: &Engine| run(e, "query", json!({ "view": "today", "today": "2026-11-25" }));
    assert_eq!(today(&e)["cards"].as_array().unwrap().len(), 1);
    let done = run(&e, "set_property", json!({ "node": "交房租了", "key": "done", "value": "true" }));
    assert_eq!(today(&e)["total"], 0);

    // 重开：属性从 Markdown 读回，类型照样认。
    drop(e);
    let e = open(&dir);
    let card = run(&e, "read", json!({ "node": "交房租了" }));
    assert_eq!(card["props"], json!({ "due": "2026-11-20", "tags": ["生活", "钱"], "done": true }));
    let board = run(&e, "query", json!({ "group": "tags", "sort": [{ "key": "due", "desc": true }] }));
    assert_eq!(board["cards"][0]["title"], "读书");
    assert_eq!(board["groups"][0]["value"], "生活");

    // 撤销：勾掉的回到没做完；再倒着撤（后来的改动挡着前面的撤销）到一个属性都没有。
    e.exec("undo", json!({ "ops": [done["op"]] }), &Ctx::new(Actor::User)).unwrap();
    assert_eq!(today(&e)["total"], 1);
    for op in [&renamed, &tags, &due] {
        e.exec("undo", json!({ "ops": [op["op"]] }), &Ctx::new(Actor::User)).unwrap();
    }
    assert_eq!(today(&e)["total"], 0);
    assert_eq!(run(&e, "read", json!({ "node": "交房租" }))["props"], json!({}));
    drop(e);
    remove(dir);
}

/// 别的编辑器手写的多行属性：块里的空行、长得像关系的行都是这个属性的原文，软件改别的属性重写文件时一字不丢，
/// 也不会把那行当成关系。
#[test]
fn hand_written_block_survives_rewrite() {
    let dir = temp("props-block");
    let e = open(&dir);
    let ctx = Ctx::new(Actor::Ai);
    e.exec("create", json!({ "title": "手写" }), &ctx).unwrap();
    drop(e);
    let file = find_md(&dir, "手写");
    let block = "notes: |\n  第一段\n\n  第二段\n  - { type: supports, to: x }\n";
    let text = std::fs::read_to_string(&file).unwrap().replacen("\n---\n", &format!("\n{block}---\n"), 1);
    std::fs::write(&file, text).unwrap();

    let e = open(&dir);
    e.exec("set_property", json!({ "node": "手写", "key": "due", "value": "2026-12-01" }), &ctx).unwrap();
    let card = e.exec("read", json!({ "node": "手写" }), &ctx).unwrap();
    assert_eq!(card["relations"].as_array().map_or(0, Vec::len), 0);
    drop(e);
    assert!(std::fs::read_to_string(&file).unwrap().contains(block));
    remove(dir);
}

/// 知识库里标题是这个的 Markdown 文件（文件名按标题起）。
fn find_md(dir: &std::path::Path, title: &str) -> std::path::PathBuf {
    let mut stack = vec![dir.to_path_buf()];
    while let Some(d) = stack.pop() {
        for f in std::fs::read_dir(d).unwrap().flatten() {
            let p = f.path();
            if p.is_dir() {
                stack.push(p);
            } else if p.extension().is_some_and(|x| x == "md") && p.file_stem().is_some_and(|s| s.to_string_lossy().contains(title)) {
                return p;
            }
        }
    }
    panic!("找不到 {title}.md")
}
