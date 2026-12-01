//! 操作日志归档和中文全文检索。

mod common;

use std::{fs, sync::Arc};

use common::*;
use kb_command::{Ctx, Engine};
use kb_domain::{Actor, Id, Store};
use kb_store::{Core, Vault};
use serde_json::json;

/// 读不懂的日志行（别的版本写的、坏数据）：库照常打开和写入；它自己和它之前的操作不许撤销（不知道它改过什么），之后的照常撤销；库里那行一字不动。
#[test]
fn unreadable_op_rows_stay_and_block_only_unsafe_undo() {
    let dir = temp("bad-row");
    let mut core = Core::open(&dir).unwrap();
    for i in 1..=2u128 {
        core.apply(&op(&format!("c{i}"), vec![create(note(i, &format!("T{i}"), "正文", vec![]))])).unwrap();
    }
    drop(core);
    let db = rusqlite::Connection::open(dir.join(".kb/kb.sqlite")).unwrap();
    db.execute("UPDATE op_log SET status='pending', forward='[{\"future\":1}]' WHERE id='c2'", []).unwrap();
    let mut core = Core::open(&dir).unwrap();
    assert_eq!(core.apply(&op("c2", vec![])).unwrap(), 2, "读不懂的行也算做过");
    core.apply(&op("c3", vec![create(note(3, "T3", "正文", vec![]))])).unwrap();
    drop(core);
    let vault = Arc::new(Vault::open(&dir).unwrap());
    assert_eq!(vault.readable_ops_after(0).unwrap().len(), 2);
    let e = Engine::new(vault.clone(), kb_command::Settings::load(None).unwrap());
    let cx = Ctx::new(Actor::Cli);
    for blocked in ["c1", "c2"] {
        let err = e.exec("undo", json!({ "ops": [blocked] }), &cx).unwrap_err().to_string();
        assert!(err.contains("读不懂"), "{err}");
    }
    e.exec("undo", json!({ "ops": ["c3"] }), &cx).unwrap();
    let kept: (String, String) = db.query_row("SELECT status, forward FROM op_log WHERE id='c2'", [], |r| Ok((r.get(0)?, r.get(1)?))).unwrap();
    assert_eq!(kept, ("pending".to_string(), "[{\"future\":1}]".to_string()));
    assert!(vault.snapshot().nodes.contains_key(&Id(1)));
}

/// 读不懂的行只要看得出改了哪些对象，就只挡碰同一对象的撤销；卡在 pending 的行不挡归档，自己一字不动。
#[test]
fn stuck_rows_block_only_same_object_and_never_stop_archiving() {
    let dir = temp("stuck-row");
    fs::create_dir_all(&dir).unwrap();
    fs::write(dir.join("settings.toml"), "[store]\nkeep_ops = 1\n").unwrap();
    let mut core = Core::open(&dir).unwrap();
    for i in 1..=3u128 {
        core.apply(&op(&format!("c{i}"), vec![create(note(i, &format!("T{i}"), "正文", vec![]))])).unwrap();
    }
    drop(core);
    let db = rusqlite::Connection::open(dir.join(".kb/kb.sqlite")).unwrap();
    // c2：认不出的状态（别的版本写的），改动列读得懂、只碰笔记 2。
    db.execute("UPDATE op_log SET status='future' WHERE id='c2'", []).unwrap();
    let vault = Arc::new(Vault::open(&dir).unwrap());
    let e = Engine::new(vault.clone(), kb_command::Settings::load(None).unwrap());
    let cx = Ctx::new(Actor::Cli);
    e.exec("undo", json!({ "ops": ["c1"] }), &cx).unwrap();
    drop(e);
    drop(vault);
    // c3 卡成读不懂的 pending：归档越过它往后走，它原样留着。
    db.execute("UPDATE op_log SET status='pending', forward='[{\"future\":1}]' WHERE id='c3'", []).unwrap();
    let mut core = Core::open(&dir).unwrap();
    core.apply(&op("c5", vec![create(note(5, "T5", "正文", vec![]))])).unwrap();
    core.apply(&op("c6", vec![create(note(6, "T6", "正文", vec![]))])).unwrap();
    while core.maintain().unwrap() {}
    drop(core);
    let left: Vec<String> = db.prepare("SELECT id FROM op_log ORDER BY rev").unwrap().query_map([], |r| r.get(0)).unwrap().map(Result::unwrap).collect();
    assert_eq!(left, ["c2", "c3", "c6"], "c1、它的撤销、c5 都归档了");
    let kept: (String, String) = db.query_row("SELECT status, forward FROM op_log WHERE id='c3'", [], |r| Ok((r.get(0)?, r.get(1)?))).unwrap();
    assert_eq!(kept, ("pending".to_string(), "[{\"future\":1}]".to_string()));
}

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
    let err = e.exec("undo", json!({ "ops": ["c1"] }), &cx).unwrap_err().to_string();
    assert!(err.contains("已归档"), "{err}");
    assert!(vault.ops_after(1).unwrap_err().to_string().contains("已归档"));
    assert_eq!(vault.ops_after(5).unwrap().len(), 3, "检查点之后的记录完整");
    e.exec("undo", json!({ "ops": ["c8"] }), &cx).unwrap();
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
