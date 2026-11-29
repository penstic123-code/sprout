//! 摘录（design/reading.md 第 3 节）：Markdown ↔ 索引重建结果一致；`excerpt` 一次撤销；旧库升级后表补齐、索引重新填好。

mod common;

use std::{fs, sync::Arc};

use common::*;
use kb_command::{Ctx, Engine, Settings};
use kb_domain::{Actor, Id, Import, Store};
use kb_store::Vault;
use serde_json::{json, Value};

fn engine(dir: &std::path::Path) -> (Arc<Vault>, Engine) {
    let v = Arc::new(Vault::open(dir).unwrap());
    (v.clone(), Engine::new(v, Settings::load(None).unwrap()))
}

fn id(v: &Value) -> Id {
    v["id"].as_str().unwrap().parse().unwrap()
}

#[test]
fn excerpt_round_trips_and_undoes() {
    let dir = temp("excerpt");
    let (vault, e) = engine(&dir);
    let cli = Ctx::new(Actor::Cli);
    let book = id(&e.exec("create", json!({ "title": "书", "kind": "source" }), &cli).unwrap());
    // 截图由调用方先放进 files/，命令只收那里的文件名。
    let shot = vault.import_file(Import::Bytes { name: "框.png", data: b"png" }).unwrap();

    let args = |extra: Value| {
        let mut a = json!({ "book": book.to_string(), "page": 12, "rects": [[72.0, 410.5, 380.2, 14.0]], "quote": "前后 \"各\" 一小段" });
        a.as_object_mut().unwrap().extend(extra.as_object().unwrap().clone());
        a
    };
    let text = e.exec("excerpt", args(json!({ "text": "原文一\n原文二", "pos": [5.0, 6.0] })), &cli).unwrap();
    let img = e.exec("excerpt", json!({ "book": book.to_string(), "page": 3, "rects": [[0.0, 0.0, 9.0, 9.0]], "image": shot }), &cli).unwrap();
    assert!(e.exec("excerpt", json!({ "book": book.to_string(), "page": 3, "image": "../x.png" }), &cli).is_err(), "只收文件名，不收路径");

    let (t, i) = (id(&text), id(&img));
    let s = vault.snapshot();
    assert_eq!(s.nodes[&t].body, "> 原文一\n> 原文二\n");
    assert_eq!(s.nodes[&t].title, "", "PDF 摘录卡默认不带标题，来源由 excerpt_of 与 excerpt_at 记录");
    assert_eq!(s.instances.len(), 1, "只有给了 pos 的上板");
    assert!(s.nodes[&i].body.contains("../files/框.png"));
    let marks = vault.excerpts(book).unwrap();
    assert_eq!(marks.iter().map(|(n, m)| (*n, m.page)).collect::<Vec<_>>(), [(i, Some(3)), (t, Some(12))], "按页排");
    assert_eq!(marks[1].1.rects, [[72.0, 410.5, 380.2, 14.0]]);

    // 撤销图片摘录：卡、关系、索引一次都没了；截图文件留着。
    e.exec("undo", json!({ "op": img["op"] }), &cli).unwrap();
    assert!(!vault.snapshot().nodes.contains_key(&i));
    assert_eq!(vault.excerpts(book).unwrap().iter().map(|(n, _)| *n).collect::<Vec<_>>(), [t]);
    assert!(dir.join("files/框.png").exists());

    // 往返：关库、丢掉整个 SQLite，只靠 Markdown 重建，笔记、关系、文件、索引都一样。
    let shape = |s: &kb_domain::Snapshot| (canon(s).lines().skip(1).take(2).map(String::from).collect::<Vec<_>>(), s.relations.len());
    let (want, want_files, want_marks) = (shape(&vault.snapshot()), files(&dir), vault.excerpts(book).unwrap());
    drop((e, vault));
    fs::remove_file(dir.join(".kb/kb.sqlite")).unwrap();
    let (vault, _e) = engine(&dir);
    assert_eq!(shape(&vault.snapshot()), want);
    assert_eq!(files(&dir), want_files);
    assert_eq!(vault.excerpts(book).unwrap(), want_marks);
}

#[test]
fn old_vault_upgrades() {
    let dir = temp("excerpt-upgrade");
    let (book, t) = {
        let (vault, e) = engine(&dir);
        let cli = Ctx::new(Actor::Cli);
        let book = id(&e.exec("create", json!({ "title": "书" }), &cli).unwrap());
        let t = id(&e.exec("excerpt", json!({ "book": book.to_string(), "cfi": "epubcfi(/6/14!/4/2/8:31)", "text": "字" }), &cli).unwrap());
        vault.set_reading(book, "12").unwrap();
        (book, t)
    };
    // 造出上一版的库：没有两张新表，派生表版本是 6。
    let c = rusqlite::Connection::open(dir.join(".kb/kb.sqlite")).unwrap();
    c.execute_batch("DROP TABLE excerpt_index; DROP TABLE reading; UPDATE meta SET v=6 WHERE k='derived';").unwrap();
    drop(c);

    let vault = Vault::open(&dir).unwrap();
    let marks = vault.excerpts(book).unwrap();
    assert_eq!((marks.len(), marks[0].0, marks[0].1.cfi.as_deref()), (1, t, Some("epubcfi(/6/14!/4/2/8:31)")));
    assert_eq!(vault.reading(book).unwrap(), None);
    vault.set_reading(book, "30").unwrap();
    assert_eq!(vault.reading(book).unwrap().as_deref(), Some("30"));
}
