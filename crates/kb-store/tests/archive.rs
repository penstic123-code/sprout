//! 操作日志归档和中文全文检索。

mod common;

use std::{fs, sync::Arc};

use common::*;
use kb_command::{Ctx, Engine};
use kb_domain::{Actor, Id, Store};
use kb_store::{Core, Vault};
use serde_json::json;

#[test]
fn undo_and_replay_before_checkpoint_fail_clearly() {
    let dir = temp("archive");
    fs::create_dir_all(&dir).unwrap();
    fs::write(dir.join("settings.toml"), "[store]\nkeep_ops = 3\n").unwrap();
    let mut core = Core::open(&dir).unwrap();
    for i in 1..=8u128 {
        core.apply(&op(&format!("c{i}"), vec![create(note(i, &format!("T{i}"), "正文", vec![]))])).unwrap();
    }
    assert!(core.maintain().unwrap());
    assert!(!core.maintain().unwrap(), "第二次没有可归档的了");
    drop(core);

    let vault = Arc::new(Vault::open(&dir).unwrap());
    let e = Engine::new(vault.clone(), kb_command::Settings::load(None).unwrap());
    let cx = Ctx::new(Actor::Cli);
    let err = e.exec("undo", json!({ "op": "c1" }), &cx).unwrap_err().to_string();
    assert!(err.contains("已归档"), "{err}");
    assert!(vault.ops_after(1).unwrap_err().to_string().contains("已归档"));
    assert_eq!(vault.ops_after(5).unwrap().len(), 3, "检查点之后的记录完整");
    e.exec("undo", json!({ "op": "c8" }), &cx).unwrap();
    assert!(!vault.snapshot().nodes.contains_key(&Id(8)));
}

/// 投递口靠"同一个操作 id 再交一次当成做过"防重复：这条操作归档了也一样，不能报"已归档"。
#[test]
fn resubmitting_archived_op_is_done() {
    let dir = temp("archive-resubmit");
    fs::create_dir_all(&dir).unwrap();
    fs::write(dir.join("settings.toml"), "[store]\nkeep_ops = 3\n").unwrap();
    let mut core = Core::open(&dir).unwrap();
    for i in 1..=8u128 {
        core.apply(&op(&format!("c{i}"), vec![create(note(i, &format!("T{i}"), "正文", vec![]))])).unwrap();
    }
    assert!(core.maintain().unwrap());
    let again = core.apply(&op("c1", vec![create(note(1, "T1", "正文", vec![]))])).unwrap();
    assert_eq!(again, 1, "归档过的操作再交，回原来的版本号");
}

#[test]
fn short_chinese_queries_hit() {
    let dir = temp("fts-cjk");
    let vault = Vault::open(&dir).unwrap();
    vault.apply(op("a", vec![create(note(1, "全文检索", "中文分词与相关性", vec![])), create(note(2, "杂记", "检查索引文件", vec![]))])).unwrap();
    let hits = |q: &str| vault.search(q, 10).unwrap();
    assert!(hits("文").contains(&Id(1)), "一个字能命中");
    assert!(hits("检索").contains(&Id(1)), "两个字能命中");
    assert!(!hits("检索").contains(&Id(2)), "隔开的两个字不算命中双字词");
    assert!(hits("全文检索").contains(&Id(1)));
}
