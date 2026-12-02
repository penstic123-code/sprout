//! 数据库损坏或丢失：打开时识别、坏文件改名留着、从 Markdown 重建，并告诉调用方丢了什么。

mod common;

use std::fs;

use common::*;
use kb_domain::{Id, Instance, Region, Store};
use kb_store::Vault;

fn build(dir: &std::path::Path) -> String {
    let v = Vault::open(dir).unwrap();
    v.apply(op("r1", vec![create(note(1, "甲", "见 [[乙]] 甲的正文", vec![])), create(note(2, "乙", "乙", vec![(kb_domain::RelationKind::Contains, 1)]))])).unwrap();
    let region = Region { id: Id(80), name: "板".into(), bounds: [0.0, 0.0, 1.0, 1.0], style: None, page: None };
    let inst = Instance { id: Id(70), node: Id(1), region: Id(80), parent: None, pos: [3.0, 4.0], size: None, style: None, pad: None, z: None };
    v.apply(op("r2", vec![kb_domain::Change::Region { before: None, after: Some(region) }, kb_domain::Change::Instance { before: None, after: Some(inst) }])).unwrap();
    let s = v.snapshot();
    let mut nodes: Vec<_> = s.nodes.values().map(|n| format!("{n:?}")).collect();
    let mut rels: Vec<_> = s.relations.iter().map(|r| format!("{r:?}")).collect();
    nodes.sort();
    rels.sort();
    format!("{nodes:?}{rels:?}")
}

fn broken(dir: &std::path::Path) -> Vec<String> {
    fs::read_dir(dir.join(".kb")).unwrap().map(|e| e.unwrap().file_name().to_string_lossy().into_owned()).filter(|n| n.contains(".broken-")).collect()
}

fn check(name: &str, damage: impl Fn(&std::path::Path), kept: bool) {
    let dir = temp(name);
    let want = build(&dir);
    let db = dir.join(".kb").join("kb.sqlite");
    damage(&db);

    let v = Vault::open(&dir).unwrap();
    assert_eq!(v.recovery().is_some_and(|r| r.kept.is_some()), kept, "{name}");
    assert!(v.recovery().is_some(), "{name}");
    let s = v.snapshot();
    let mut nodes: Vec<_> = s.nodes.values().map(|n| format!("{n:?}")).collect();
    let mut rels: Vec<_> = s.relations.iter().map(|r| format!("{r:?}")).collect();
    nodes.sort();
    rels.sort();
    assert_eq!(format!("{nodes:?}{rels:?}"), want, "{name}：笔记和关系从 Markdown 回来");
    assert!(s.instances.is_empty() && s.regions.is_empty(), "{name}：白板位置回不来");
    assert_eq!(v.search("正文", 5).unwrap(), vec![Id(1)], "{name}：全文索引回来");
    assert_eq!(broken(&dir).is_empty(), !kept, "{name}：坏文件留着");
    v.apply(op("after", vec![create(note(3, "丙", "丙", vec![]))])).unwrap();
    drop(v);
    let v = Vault::open(&dir).unwrap();
    assert!(v.recovery().is_none(), "{name}：重建之后再打开是正常库");
    assert_eq!(v.snapshot().nodes.len(), 3);
    drop(v);
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn truncated() {
    check("rec-trunc", |db| {
        let len = fs::metadata(db).unwrap().len();
        fs::OpenOptions::new().write(true).open(db).unwrap().set_len(len / 2).unwrap();
    }, true);
}

#[test]
fn garbage() {
    check("rec-garbage", |db| fs::write(db, vec![0xA7u8; 20000]).unwrap(), true);
}

#[test]
fn deleted() {
    check("rec-deleted", |db| {
        fs::remove_file(db).unwrap();
        let _ = fs::remove_file(db.with_extension("sqlite-wal"));
        let _ = fs::remove_file(db.with_extension("sqlite-shm"));
    }, false);
}

/// 正常关库之后不能留下 -wal（否则下次打开认为上次没正常关，每次都做完整 quick_check）。
#[test]
fn clean_close_leaves_no_wal() {
    let dir = temp("clean-wal");
    let vault = kb_store::Vault::open(&dir).unwrap();
    vault.apply(op("a", vec![create(note(1, "甲", "x", vec![]))])).unwrap();
    drop(vault);
    assert!(!dir.join(".kb/kb.sqlite-wal").exists(), "关库后 -wal 应当没了");
    let _ = std::fs::remove_dir_all(&dir);
}
