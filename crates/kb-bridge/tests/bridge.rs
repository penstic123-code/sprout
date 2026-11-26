//! 一个库一个主人（architecture.md 3.1）：
//! 1. 主人锁挡住第二个直接打开的；
//! 2. 经管道转发的调用和直接开库的结果一样（回答文字、操作日志里的 actor、撤销）；
//! 3. 程序来拿库时，开着库的 kb-mcp 让出来。
//! "主人"和"客户端"在同一个进程里：锁跟句柄走、管道走系统，和两个进程是同一回事。

use std::{fs, path::PathBuf, sync::Arc};

use kb_bridge::{answer, claim, serve, Call, Link};
use kb_command::Engine;
use kb_domain::{Actor, StoreError};
use kb_store::Vault;
use serde_json::{json, Value};

fn temp(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("kb-bridge-{name}-{}", std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).unwrap();
    dir
}

fn engine(vault: Vault) -> Arc<Engine> {
    Arc::new(Engine::new(Arc::new(vault), kb_command::Settings::load(None).unwrap()))
}

fn call(name: &str, args: Value, actor: Actor, text: bool) -> Call {
    Call { name: name.into(), args, actor, text }
}

/// `#12` 这样的短编号换成 `#`。
fn unnumber(s: &str) -> String {
    let mut out = String::new();
    let mut digits = false;
    for ch in s.chars() {
        if !(digits && ch.is_ascii_digit()) {
            out.push(ch);
        }
        digits = ch == '#' || (digits && ch.is_ascii_digit());
    }
    out
}

#[test]
fn lock_blocks_second_opener() {
    let dir = temp("lock");
    let first = Vault::open(&dir).unwrap();
    assert!(matches!(Vault::open(&dir), Err(StoreError::Busy)));
    drop(first);
    Vault::open(&dir).expect("放开之后能打开");
    let _ = fs::remove_dir_all(&dir);
}

/// 禁用名单归主人：mcp 的聊天命令被挡，调用里没有 deny 可以带；cli 不受这份名单管。
#[test]
fn owner_denies_chat_commands_to_mcp() {
    let dir = temp("deny");
    let e = engine(Vault::open(&dir).unwrap());
    for name in kb_bridge::MCP_DENY {
        assert!(answer(&e, &call(name, json!({}), Actor::Mcp, true)).reply.is_err(), "{name}");
    }
    let _ = fs::remove_dir_all(&dir);
}

/// 同一串调用：一份直接交给主人的 `answer`，一份经管道转发。回答、日志、撤销都要一样。
#[test]
fn forwarded_matches_direct() {
    let (a, b) = (temp("direct"), temp("remote"));
    let direct = engine(Vault::open(&a).unwrap());
    let owner = engine(Vault::open(&b).unwrap());
    let served = owner.clone();
    let listener = serve(&b, move |c| answer(&served, &c).reply).unwrap();
    let link = Link::new(&b, false, |_| panic!("主人开着，客户端不该自己开库")).unwrap();

    let steps = [
        call("create", json!({ "title": "甲", "body": "第一张" }), Actor::Cli, false),
        call("create", json!({ "title": "乙", "body": "第二张" }), Actor::Mcp, true),
        call("place", json!({ "node": "甲", "region": "板", "pos": [0.0, 0.0] }), Actor::Mcp, true),
        call("place", json!({ "node": "乙", "region": "板", "pos": [200.0, 0.0] }), Actor::Mcp, true),
        call("connect", json!({ "from": "乙", "to": "甲", "type": "supports" }), Actor::Mcp, true),
        call("board_summary", json!({ "region": "板" }), Actor::Mcp, true),
        // 禁用名单两条路都挡
        call("chat_session", json!({}), Actor::Mcp, true),
    ];
    for c in &steps {
        let (d, r) = (answer(&direct, c).reply, link.call(c));
        match (&d, &r) {
            // 文字回答除短编号外逐字相同（同一次回答里几个新 id 谁先拿号不定，编号抹掉再比）
            (Ok(Value::String(x)), Ok(Value::String(y))) => assert_eq!(unnumber(x), unnumber(y), "{}", c.name),
            // JSON 回答里有新生成的长 id，比字段和版本号
            (Ok(Value::Object(x)), Ok(Value::Object(y))) => {
                assert_eq!(x.keys().collect::<Vec<_>>(), y.keys().collect::<Vec<_>>(), "{}", c.name);
                assert_eq!(x.get("rev"), y.get("rev"), "{}", c.name);
            }
            (Err(_), Err(_)) => {}
            _ => panic!("{} 两条路不一样：{d:?} / {r:?}", c.name),
        }
    }
    // 自称 user 的转发不认
    assert!(link.call(&call("create", json!({ "title": "冒名" }), Actor::User, false)).is_err());

    // 撤销最后一次写入（连线），两边都回到没有关系的样子
    let last = |e: &Engine| e.store().ops_after(0).unwrap().last().unwrap().op.id.clone();
    let (da, ra) = (last(&direct), last(&owner));
    answer(&direct, &call("undo", json!({ "op": da }), Actor::Cli, false)).reply.unwrap();
    link.call(&call("undo", json!({ "op": ra }), Actor::Cli, false)).unwrap();
    let (ds, rs) = (direct.store().snapshot(), owner.store().snapshot());
    assert_eq!(ds.rev, rs.rev);
    assert_eq!(ds.nodes.len(), rs.nodes.len());
    assert_eq!(ds.relations.len(), rs.relations.len());
    let actors = |e: &Engine| e.store().ops_after(0).unwrap().into_iter().map(|r| r.op.actor).collect::<Vec<_>>();
    assert_eq!(actors(&direct), actors(&owner));
    assert_eq!(actors(&owner)[..2], [Actor::Cli, Actor::Mcp], "转发来的写入照旧记成 cli / mcp");

    drop(listener);
    drop((direct, owner));
    let _ = (fs::remove_dir_all(&a), fs::remove_dir_all(&b));
}

/// kb-mcp 先开着库（自己当主人、开着管道），程序来拿：它让出来，之后它的调用转发给程序。
#[test]
fn mcp_yields_to_app() {
    let dir = temp("yield");
    let mcp = Link::new(&dir, true, |_| {}).unwrap();
    let made = mcp.call(&call("create", json!({ "title": "先写的" }), Actor::Mcp, true)).unwrap();
    assert!(made.as_str().is_some());

    let app = engine(claim(&dir).expect("kb-mcp 应当让出来"));
    let served = app.clone();
    let listener = serve(&dir, move |c| answer(&served, &c).reply).unwrap();
    mcp.call(&call("create", json!({ "title": "后写的" }), Actor::Mcp, true)).unwrap();
    let snap = app.store().snapshot();
    let mut titles: Vec<_> = snap.nodes.values().map(|n| n.title.as_str()).collect();
    titles.sort();
    assert_eq!(titles, ["先写的", "后写的"]);

    // 另一个程序窗口来拿：程序不让
    assert!(claim(&dir).is_err());
    drop(listener);
    drop(app);
    let _ = fs::remove_dir_all(&dir);
}
