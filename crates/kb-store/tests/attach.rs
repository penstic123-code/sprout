//! attach（design/canvas-objects.md「交互」）：复制文件 → 建笔记 → 摆实例是一次撤销；撤销不删 files/ 里的文件；
//! 同名同内容复用、同名不同内容加后缀；复制失败什么都不留（没有笔记、没有半截文件）。

mod common;

use std::{fs, sync::Arc};

use common::*;
use kb_command::{Ctx, Engine, Settings};
use kb_domain::{Actor, Store};
use kb_store::Vault;
use serde_json::json;

#[test]
fn attach_is_one_undo_and_keeps_the_file() {
    let dir = temp("attach");
    let outside = temp("attach-src");
    fs::create_dir_all(&outside).unwrap();
    let src = outside.join("杯子 (1).png");
    fs::write(&src, b"png-bytes").unwrap();
    let vault = Arc::new(Vault::open(&dir).unwrap());
    let e = Engine::new(vault.clone(), Settings::load(None).unwrap());
    let cli = Ctx::new(Actor::Cli);

    let out = e.exec("attach", json!({ "file": src, "pos": [10.0, 20.0], "size": [200.0, 150.0] }), &cli).unwrap();
    assert_eq!(out["file"], "杯子 (1).png");
    let s = vault.snapshot();
    let node = &s.nodes[&out["id"].as_str().unwrap().parse().unwrap()];
    assert_eq!((node.kind.as_str(), node.title.as_str()), ("photo", "杯子 (1)"));
    assert!(node.body.contains("../files/杯子 (1).png"));
    assert_eq!(s.instances.len(), 1);
    assert_eq!(s.instances[0].size, Some([200.0, 150.0]));
    assert_eq!(fs::read(dir.join("files/杯子 (1).png")).unwrap(), b"png-bytes");
    assert!(fs::read(&src).is_ok(), "原文件不动");

    // 一次撤销：笔记和实例都没了，files/ 里的文件还在。
    e.exec("undo", json!({ "ops": [out["op"]] }), &cli).unwrap();
    let s = vault.snapshot();
    assert!(s.nodes.is_empty() && s.instances.is_empty());
    assert!(dir.join("files/杯子 (1).png").exists());

    // 再放一次同一个文件：复用那份；同名不同内容：加后缀。不给 pos：只建卡（进收集盒）。
    let again = e.exec("attach", json!({ "file": src }), &cli).unwrap();
    assert_eq!(again["file"], "杯子 (1).png");
    assert!(vault.snapshot().instances.is_empty());
    fs::write(&src, b"other").unwrap();
    assert_eq!(e.exec("attach", json!({ "file": src }), &cli).unwrap()["file"], "杯子 (1) 2.png");

    // into：往已有笔记里插一行，不建新卡。
    let n = again["id"].as_str().unwrap();
    let nodes = vault.snapshot().nodes.len();
    e.exec("attach", json!({ "file": src, "into": { "note": n } }), &cli).unwrap();
    let s = vault.snapshot();
    assert_eq!(s.nodes.len(), nodes);
    assert!(s.nodes[&n.parse().unwrap()].body.ends_with("![](<../files/杯子 (1) 2.png>)\n"));
}

#[test]
fn failed_copy_leaves_nothing() {
    let dir = temp("attach-fail");
    let vault = Arc::new(Vault::open(&dir).unwrap());
    let e = Engine::new(vault.clone(), Settings::load(None).unwrap());
    let rev = vault.snapshot().rev;
    let missing = dir.join("没有这个.png");
    assert!(e.exec("attach", json!({ "file": missing, "pos": [0.0, 0.0] }), &Ctx::new(Actor::Cli)).is_err());
    assert_eq!(vault.snapshot().rev, rev);
    assert!(vault.snapshot().nodes.is_empty());
    let left: Vec<_> = fs::read_dir(dir.join("files")).map(|d| d.flatten().collect()).unwrap_or_default();
    assert!(left.is_empty(), "files/ 里不留东西：{left:?}");
}

/// 编辑页插图（design/editor.md「插入图片」）：两张图一个 batch 插在第 0 块后面、依次排下，一次撤销只拿掉这两行，正文回到原样，files/ 里的文件留着。
#[test]
fn insert_into_note_is_one_undo() {
    let dir = temp("attach-into");
    let outside = temp("attach-into-src");
    fs::create_dir_all(&outside).unwrap();
    let (a, b) = (outside.join("a.png"), outside.join("b.jpg"));
    fs::write(&a, b"a").unwrap();
    fs::write(&b, b"b").unwrap();
    let vault = Arc::new(Vault::open(&dir).unwrap());
    let e = Engine::new(vault.clone(), Settings::load(None).unwrap());
    let cli = Ctx::new(Actor::Cli);
    let body = "第一段\n\n第二段\n";
    let id = e.exec("create", json!({ "title": "笔记", "body": body }), &cli).unwrap()["id"].as_str().unwrap().to_string();
    let step = |f: &std::path::Path, k: usize| json!({ "name": "attach", "args": { "file": f, "into": { "note": id, "after_block": k } } });
    let out = e.exec("batch", json!({ "commands": [step(&a, 0), step(&b, 1)] }), &cli).unwrap();
    let node: kb_domain::Id = id.parse().unwrap();
    assert_eq!(vault.snapshot().nodes[&node].body, "第一段\n\n![](<../files/a.png>)\n\n![](<../files/b.jpg>)\n\n第二段\n");
    e.exec("undo", json!({ "ops": [out["op"]] }), &cli).unwrap();
    assert_eq!(vault.snapshot().nodes[&node].body, body);
    assert!(dir.join("files/a.png").exists() && dir.join("files/b.jpg").exists());
}
