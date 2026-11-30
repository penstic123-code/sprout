//! 崩溃恢复（plan.md 第 10 节）：在写入流程的每一步之间中断，重启后 pending 操作被重做，
//! Markdown 与 SQLite 一致，结果和"没崩溃"完全相同。

mod common;

use std::fs;

use common::*;
use kb_domain::{Change, Id, Instance, OpStatus, Store};
use kb_store::{Core, Step, Vault};

fn base(dir: &std::path::Path) -> Core {
    let mut core = Core::open(dir).unwrap();
    core.apply(&op("b1", vec![create(note(1, "旧标题", "正文一", vec![])), create(note(2, "被删的", "正文二", vec![]))])).unwrap();
    core.apply(&op("b2", vec![create(note(3, "链接者", "见 [[旧标题]]", vec![]))])).unwrap();
    core
}

/// 一个操作里什么都有：改名（文件换名）、新建两篇、删一篇、加一个实例。
fn the_op() -> kb_domain::Operation {
    let renamed = note(1, "新标题", "正文一", vec![]);
    let inst = Instance { id: Id(70), node: Id(1), region: Id(80), parent: None, pos: [3.0, 4.0], size: None, style: None, pad: None, z: None };
    op(
        "crash-op",
        vec![
            Change::Note { before: Some(note(1, "旧标题", "正文一", vec![])), after: Some(renamed) },
            Change::Note { before: Some(note(3, "链接者", "见 [[旧标题]]", vec![])), after: Some(note(3, "链接者", "见 [[新标题]]", vec![])) },
            create(note(4, "新的甲", "甲", vec![])),
            create(note(5, "新的乙", "乙", vec![])),
            Change::Note { before: Some(note(2, "被删的", "正文二", vec![])), after: None },
            Change::Region { before: None, after: Some(kb_domain::Region { id: Id(80), name: "板".into(), bounds: [0.0, 0.0, 1.0, 1.0], style: None, page: None }) },
            Change::Instance { before: None, after: Some(inst) },
        ],
    )
}

#[test]
fn crash_recovery() {
    // 对照：不崩溃的结果。
    let ref_dir = temp("crash-ref");
    let mut core = base(&ref_dir);
    core.apply(&the_op()).unwrap();
    let (want, want_files) = (canon(&core.published().load_full()), files(&ref_dir));
    drop(core);

    for (name, step) in [("logged", Step::Logged), ("files0", Step::Files(0)), ("files1", Step::Files(1)), ("files3", Step::Files(3)), ("files4", Step::Files(4))] {
        let dir = temp(&format!("crash-{name}"));
        let mut core = base(&dir);
        core.apply_until(&the_op(), step).unwrap();
        drop(core); // 崩溃：不再做后面的步骤

        let core = Core::open(&dir).unwrap(); // 重启：重做 pending
        assert_eq!(canon(&core.published().load_full()), want, "{name}");
        assert_eq!(files(&dir), want_files, "{name}");
        drop(core);

        let vault = Vault::open(&dir).unwrap();
        assert_eq!(vault.op("crash-op").unwrap().unwrap().status, OpStatus::Done, "{name}");
        // 重复的 operation id 直接返回上次结果，不会再写一遍。
        let again = vault.apply(the_op()).unwrap();
        assert_eq!(again, vault.op("crash-op").unwrap().unwrap().rev, "{name}");
        drop(vault);
        let _ = fs::remove_dir_all(&dir);
    }
    let _ = fs::remove_dir_all(&ref_dir);
}
