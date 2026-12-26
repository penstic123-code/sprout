//! 一个库一个主人（architecture.md 3.1）：
//! 1. 主人锁挡住第二个直接打开的；
//! 2. 经管道转发的调用和直接开库的结果一样（回答文字、操作日志里的 actor、撤销）；
//! 3. 程序来拿库时，开着库的 kb-mcp 让出来。
//! "主人"和"客户端"在同一个进程里：锁跟句柄走、管道走系统，和两个进程是同一回事。

use std::{fs, path::PathBuf, sync::Arc};

use kb_bridge::{answer, claim, serve, Call, Link, View};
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
    Call { name: name.into(), args, actor, text, turn: None }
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

/// 带令牌的调用：身份和限制按主人开的凭据（actor ai + 会话，软件内 AI 的禁用名单），经管道转发也一样；
/// 写入记在凭据里不单独交给主人；作废后一律拒绝。
#[test]
fn turn_token_writes_as_the_chat_ai() {
    let dir = temp("turn");
    let e = engine(Vault::open(&dir).unwrap());
    let owner = e.clone();
    let _pipe = serve(&dir, move |c| {
        let answer = answer(&owner, &c, None);
        assert!(answer.op.is_none());
        answer.reply
    })
    .unwrap();
    let ctx = kb_command::Ctx { session: Some("s1".into()), deny: vec!["suggest".into()], ..kb_command::Ctx::new(Actor::Ai) };
    let grant = e.grant(&kb_command::new_token(), ctx, 2, Vec::new());
    let link = Link::new(&dir, false, |_| {}).unwrap();
    let say = |name: &str, args: Value| link.call(&Call { turn: Some(grant.token.clone()), ..call(name, args, Actor::Mcp, true) });

    say("create", json!({ "title": "甲" })).unwrap();
    let op = e.store().ops_after(0).unwrap().pop().unwrap().op;
    assert_eq!((op.actor, op.session.as_deref()), (Actor::Ai, Some("s1")));
    assert!(say("suggest", json!({})).is_err(), "名单里的命令用不了");
    assert!(say("create", json!({ "title": "乙" })).unwrap_err().contains(kb_command::OVER_LIMIT));
    let (done, over) = grant.close();
    assert!(over && done.len() == 1 && done[0].raw["op"].is_string());
    assert!(say("board_summary", json!({})).is_ok(), "凭据还没丢掉时读仍然可以");
    assert!(say("create", json!({ "title": "丙" })).is_err(), "作废后写不进来");
    drop(grant);
    let forged = Call { turn: Some("假的".into()), ..call("create", json!({ "title": "丁" }), Actor::Mcp, true) };
    assert!(link.call(&forged).is_err());
    assert_eq!(e.store().snapshot().nodes.len(), 1);
    let _ = fs::remove_dir_all(&dir);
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
        assert!(answer(&e, &call(name, json!({}), Actor::Mcp, true), None).reply.is_err(), "{name}");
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
    let listener = serve(&b, move |c| answer(&served, &c, None).reply).unwrap();
    let link = Link::new(&b, false, |_| panic!("主人开着，客户端不该自己开库")).unwrap();

    let steps = [
        call("create", json!({ "title": "甲", "body": "第一张" }), Actor::Cli, false),
        call("create", json!({ "title": "乙", "body": "第二张" }), Actor::Mcp, true),
        call("place", json!({ "node": "甲", "region": "板", "new": true, "pos": [0.0, 0.0] }), Actor::Mcp, true),
        call("place", json!({ "node": "乙", "region": "板", "new": true, "pos": [200.0, 0.0] }), Actor::Mcp, true),
        call("connect", json!({ "from": "乙", "to": "甲", "type": "supports" }), Actor::Mcp, true),
        call("board_summary", json!({ "region": "板" }), Actor::Mcp, true),
        // 禁用名单两条路都挡
        call("chat_session", json!({}), Actor::Mcp, true),
    ];
    for c in &steps {
        let (d, r) = (answer(&direct, c, None).reply, link.call(c));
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
    answer(&direct, &call("undo", json!({ "ops": [da] }), Actor::Cli, false), None).reply.unwrap();
    link.call(&call("undo", json!({ "ops": [ra] }), Actor::Cli, false)).unwrap();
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

/// 命令行也认 `#n`；`here` 和不填白板的 `board_summary` 跟着软件交来的现状走；没有主人时只问不开库。
#[test]
fn cli_short_ids_and_view() {
    let dir = temp("view");
    let hook = Link::new(&dir, false, |_| panic!("只问主人，不该开库")).unwrap();
    assert_eq!(hook.ask_owner(&call(kb_bridge::HERE, json!({}), Actor::Cli, true)).unwrap(), None);
    let e = engine(Vault::open(&dir).unwrap());
    let ask = |c: Call, view: Option<&View>| answer(&e, &c, view).reply.unwrap();
    let text = |c: Call, view: Option<&View>| ask(c, view).as_str().unwrap().to_string();
    ask(call("create", json!({ "title": "盒子", "body": "框" }), Actor::Cli, false), None);
    ask(call("create", json!({ "title": "里面的", "body": "选中的正文" }), Actor::Cli, false), None);
    let frame = ask(call("place", json!({ "node": "盒子", "region": "旧板", "new": true, "pos": [0.0, 0.0] }), Actor::Cli, false), None)["instance"].clone();
    let inner = ask(call("place", json!({ "node": "里面的", "region": "旧板", "new": true, "pos": [0.0, 0.0], "parent": frame }), Actor::Cli, false), None)["instance"].clone();
    ask(call("place", json!({ "node": "盒子", "region": "新板", "new": true, "pos": [0.0, 0.0] }), Actor::Cli, false), None);

    // 软件没开：给主地图那块并写明；here 什么都没有
    assert!(text(call("board_summary", json!({}), Actor::Mcp, true), None).contains("软件没开着"));
    assert_eq!(text(call(kb_bridge::HERE, json!({}), Actor::Cli, true), None), "");
    // 软件开着、人在子白板里选中一张
    let id = |v: &Value| v.as_str().unwrap().parse().unwrap();
    let view = View { here: Some(id(&frame)), selected: vec![id(&inner)], on_board: true, centre: None };
    let here = text(call(kb_bridge::HERE, json!({}), Actor::Cli, true), Some(&view));
    // 「盒子」在旧板、新板各摆一处：「当前子白板」那行认的是人此刻在的那处（全部白板那行本来就列着两块板，不算）。
    let head = here.lines().find(|l| l.starts_with("当前子白板：盒子")).unwrap_or_default();
    assert!(head.contains("「旧板」") && here.contains("选中的正文"), "{here}");
    assert_eq!(text(call("board_summary", json!({}), Actor::Mcp, true), Some(&view)), here);

    // 命令行传 `#n`：和 MCP 同一张号码表
    let made = text(call("create", json!({ "title": "要撤的" }), Actor::Mcp, true), None);
    let op = made.lines().find_map(|l| l.strip_prefix("op: ")).unwrap();
    assert!(op.starts_with('#'), "{made}");
    ask(call("undo", json!({ "ops": [op] }), Actor::Cli, false), None);
    assert!(!e.store().snapshot().nodes.values().any(|n| n.title == "要撤的"));
    drop(e);
    let _ = fs::remove_dir_all(&dir);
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
    let listener = serve(&dir, move |c| answer(&served, &c, None).reply).unwrap();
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

/// 设置文件有错：程序用默认值照样开库，kb / kb-mcp 也不能拒绝这个库。
#[test]
fn a_bad_settings_file_does_not_stop_the_link_from_opening() {
    let dir = temp("bad-settings");
    fs::write(dir.join("settings.toml"), "[replay]\ncache_size = \"不是数字\"\n").unwrap();
    let link = Link::new(&dir, false, |_| {}).unwrap();
    assert!(link.local().unwrap().is_some());
    let _ = fs::remove_dir_all(&dir);
}
