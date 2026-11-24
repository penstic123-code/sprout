//! 外部修改（commands.md 4.2）：别的编辑器改、改名、删文件，软件跟上，进操作日志，自己的写入被忽略。

mod common;

use std::{fs, thread, time::{Duration, Instant}};

use common::*;
use kb_domain::{Actor, Id, Store};
use kb_store::{Core, Vault};

#[test]
fn external_edit_via_watcher() {
    let dir = temp("ext-edit");
    let mut core = Core::open(&dir).unwrap();
    core.apply(&op("a", vec![create(note(1, "甲", "旧正文", vec![]))])).unwrap();
    drop(core);
    let vault = Vault::open(&dir).unwrap();
    let path = dir.join("notes/甲.md");
    fs::write(&path, fs::read_to_string(&path).unwrap().replace("旧正文", "新正文")).unwrap();
    let t = Instant::now();
    while vault.snapshot().nodes[&Id(1)].body != "新正文" {
        assert!(t.elapsed() < Duration::from_secs(3), "1 秒内应当跟上");
        thread::sleep(Duration::from_millis(20));
    }
    let ops = vault.ops_after(1).unwrap();
    assert_eq!(ops.len(), 1, "自己写的不触发第二次");
    assert_eq!(ops[0].op.actor, Actor::External);
    drop(vault);
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn external_rename_rewrites_links() {
    let dir = temp("ext-rename");
    let mut core = Core::open(&dir).unwrap();
    core.apply(&op("a", vec![create(note(1, "旧名", "x", vec![])), create(note(2, "链接者", "见 [[旧名]]", vec![]))])).unwrap();
    fs::rename(dir.join("notes/旧名.md"), dir.join("notes/新名.md")).unwrap();
    assert!(core.scan().unwrap());
    let snap = core.published().load_full();
    assert_eq!(snap.nodes[&Id(1)].title, "新名");
    assert_eq!(snap.nodes[&Id(2)].body, "见 [[新名]]");
    assert!(snap.relations.iter().any(|r| r.from == Id(2) && r.to == Id(1)));
    assert!(files(&dir).contains_key("新名.md") && !files(&dir).contains_key("旧名.md"));
    assert!(!core.scan().unwrap(), "再扫一次没有新东西");
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn external_delete() {
    let dir = temp("ext-delete");
    let mut core = Core::open(&dir).unwrap();
    core.apply(&op("a", vec![create(note(1, "甲", "x", vec![])), create(note(2, "乙", "y", vec![]))])).unwrap();
    fs::remove_file(dir.join("notes/甲.md")).unwrap();
    assert!(core.scan().unwrap());
    let snap = core.published().load_full();
    assert!(!snap.nodes.contains_key(&Id(1)) && snap.nodes.contains_key(&Id(2)));
    let _ = fs::remove_dir_all(&dir);
}
