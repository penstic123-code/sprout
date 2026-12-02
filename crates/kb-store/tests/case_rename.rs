//! 只改大小写的改名：大小写不敏感的磁盘上新旧路径是同一个文件，不能当成两个文件处理（删旧或当副本）。

mod common;

use std::fs;

use common::*;
use kb_domain::{Change, Id};
use kb_store::Core;

fn names(dir: &std::path::Path) -> Vec<String> {
    files(dir).into_keys().collect()
}

#[test]
fn retitle_case_only_keeps_the_file() {
    if !cfg!(windows) && !cfg!(target_os = "macos") {
        return; // 大小写敏感的磁盘上是两个文件，不是这个 bug
    }
    let dir = temp("case-retitle");
    let mut core = Core::open(&dir).unwrap();
    let before = note(1, "Note", "正文", vec![]);
    core.apply(&op("a", vec![create(before.clone())])).unwrap();
    let after = note(1, "note", "正文", vec![]);
    core.apply(&op("b", vec![Change::Note { before: Some(before), after: Some(after) }])).unwrap();
    assert_eq!(names(&dir), vec!["note.md".to_string()], "文件还在，名字跟着标题");
    assert_eq!(core.published().load_full().nodes[&Id(1)].title, "note");
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn external_case_rename_is_a_rename() {
    if !cfg!(windows) && !cfg!(target_os = "macos") {
        return;
    }
    let dir = temp("case-ext");
    let mut core = Core::open(&dir).unwrap();
    core.apply(&op("a", vec![create(note(1, "Note", "x", vec![]))])).unwrap();
    fs::rename(dir.join("notes/Note.md"), dir.join("notes/note.md")).unwrap();
    core.scan().unwrap();
    let snap = core.published().load_full();
    assert_eq!(snap.nodes.len(), 1, "不能多出一张副本卡");
    assert_eq!(snap.nodes[&Id(1)].title, "note");
    let _ = fs::remove_dir_all(&dir);
}
