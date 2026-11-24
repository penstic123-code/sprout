//! 并发写（plan.md 第 10 节）：8 个线程同时发带 expected_revision 的命令，
//! 结果等同于某个串行顺序，过期版本全部被拒，没有丢失的更新。

use std::{fs, sync::Arc, thread};

use kb_command::{Ctx, Engine, Error};
use kb_domain::{Actor, StoreError};
use kb_store::Vault;
use serde_json::json;

#[test]
fn concurrent_writes() {
    let dir = std::env::temp_dir().join(format!("kb-cli-test-concurrent-{}", std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    let e = Arc::new(Engine::new(Arc::new(Vault::open(&dir).unwrap()), kb_command::Settings::load(None).unwrap()));

    // 1. 8 个线程各建 10 篇：每次用 plan 时看到的版本号，被拒就重新读再来。
    let conflicts: usize = (0..8)
        .map(|t| {
            let e = e.clone();
            thread::spawn(move || {
                let mut conflicts = 0;
                for i in 0..10 {
                    loop {
                        match e.exec("create", json!({ "title": format!("t{t}-{i}") }), &Ctx::new(Actor::Cli)) {
                            Ok(_) => break,
                            Err(Error::Store(StoreError::Conflict { .. })) => conflicts += 1,
                            Err(other) => panic!("{other}"),
                        }
                    }
                }
                conflicts
            })
        })
        .collect::<Vec<_>>()
        .into_iter()
        .map(|h| h.join().unwrap())
        .sum();

    let snap = e.store().snapshot();
    assert_eq!(snap.nodes.len(), 80, "没有丢失的更新");
    assert_eq!(snap.rev, 80);
    // 操作日志是 1..=80 连续的一条线，就是某个串行顺序。
    let log = e.store().ops_after(0).unwrap();
    assert_eq!(log.iter().map(|r| r.rev).collect::<Vec<_>>(), (1..=80).collect::<Vec<u64>>());
    println!("重试次数（被拒的过期写入）：{conflicts}");

    // 2. 8 个线程拿着同一个版本号同时写：只有一个成功，其余 7 个全被拒。
    let rev = snap.rev;
    let wins = (0..8)
        .map(|t| {
            let e = e.clone();
            thread::spawn(move || {
                let ctx = Ctx { expected_rev: Some(rev), ..Ctx::new(Actor::Cli) };
                e.exec("create", json!({ "title": format!("same-{t}") }), &ctx)
            })
        })
        .collect::<Vec<_>>()
        .into_iter()
        .map(|h| h.join().unwrap())
        .filter(|r| match r {
            Ok(_) => true,
            Err(Error::Store(StoreError::Conflict { current })) => {
                assert!(*current > rev);
                false
            }
            Err(other) => panic!("{other}"),
        })
        .count();
    assert_eq!(wins, 1);
    assert_eq!(e.store().snapshot().nodes.len(), 81);

    // 3. 过期版本号一律被拒，什么都不写。
    let stale = Ctx { expected_rev: Some(0), ..Ctx::new(Actor::Cli) };
    assert!(matches!(e.exec("create", json!({ "title": "过期" }), &stale), Err(Error::Store(StoreError::Conflict { .. }))));
    assert_eq!(e.store().snapshot().nodes.len(), 81);
    drop(e);
    let _ = fs::remove_dir_all(&dir);
}
