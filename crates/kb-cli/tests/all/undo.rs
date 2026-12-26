//! 撤销（architecture.md 第 5 节）：随机命令序列逐条执行再逐条撤销，最终状态等于初始状态；
//! 对象被后续操作改过时撤销返回冲突。放在 kb-cli 里是因为只有这里同时接着命令层和存储。

use std::{collections::BTreeMap, fs, path::Path, sync::Arc};

use kb_command::{Ctx, Engine, Error};
use kb_domain::{Actor, Snapshot};
use kb_store::Vault;

use crate::common;
use common::{remove, temp};
use serde_json::{json, Value};

fn engine(dir: &Path) -> Engine {
    Engine::new(Arc::new(Vault::open(dir).unwrap()), kb_command::Settings::load(None).unwrap())
}


/// 快照的规范文字（不含版本号：撤销本身也会让版本号加一）。
fn canon(s: &Snapshot) -> String {
    let mut nodes: Vec<_> = s.nodes.values().map(|n| format!("{n:?}")).collect();
    let mut rels: Vec<_> = s.relations.iter().map(|r| format!("{r:?}")).collect();
    let mut regions: Vec<_> = s.regions.values().map(|r| format!("{r:?}")).collect();
    nodes.sort();
    rels.sort();
    regions.sort();
    format!("{}\n{}\n{:?}\n{}", nodes.join("\n"), rels.join("\n"), s.instances, regions.join("\n"))
}

fn files(dir: &Path) -> BTreeMap<String, Vec<u8>> {
    fs::read_dir(dir.join("notes")).unwrap().map(|e| e.unwrap().path()).map(|p| (p.file_name().unwrap().to_string_lossy().into_owned(), fs::read(&p).unwrap())).collect()
}

struct Rng(u64);

impl Rng {
    fn below(&mut self, n: usize) -> usize {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        (self.0 % n as u64) as usize
    }
}

#[test]
fn undo_restores_initial_state() {
    let dir = temp("undo");
    let e = engine(&dir);
    let ctx = Ctx::new(Actor::Cli);
    let run = |name: &str, args: Value| e.exec(name, args, &ctx);

    // 初始状态：已经有几篇、一个实例、一条关系。
    let mut titles: Vec<String> = ["甲", "乙", "丙"].map(String::from).to_vec();
    for t in &titles {
        run("create", json!({ "title": t, "body": format!("[[{}]] 初始", titles[0]) })).unwrap();
    }
    let placed = run("place", json!({ "node": "甲", "region": "板", "new": true, "pos": [1.0, 2.0] })).unwrap();
    let mut instances = vec![placed["instance"].as_str().unwrap().to_string()];
    run("connect", json!({ "from": "甲", "to": "乙", "type": "supports" })).unwrap();
    let (want, want_files) = (canon(&e.store().snapshot()), files(&dir));

    let mut rng = Rng(0x2545F4914F6CDD1D);
    let mut ops = Vec::new();
    for k in 0..80 {
        let pick = |rng: &mut Rng, v: &Vec<String>| v[rng.below(v.len())].clone();
        let (t1, t2) = (pick(&mut rng, &titles), pick(&mut rng, &titles));
        let r = match rng.below(7) {
            0 => run("create", json!({ "title": format!("n{k}"), "body": format!("见 [[{t1}]]") })).inspect(|_| titles.push(format!("n{k}"))),
            1 => run("patch", json!({ "node": t1, "body": format!("新正文 {k} [[{t2}]]") })),
            2 => run("patch", json!({ "node": t1, "title": format!("r{k}") })).inspect(|_| {
                let at = titles.iter().position(|t| *t == t1).unwrap();
                titles[at] = format!("r{k}");
            }),
            3 => run("place", json!({ "node": t1, "region": if k % 2 == 0 { "板" } else { "新板" }, "pos": [k as f64, 0.5] }))
                .inspect(|o| instances.push(o["instance"].as_str().unwrap().to_string())),
            4 => run("move", json!({ "instance": instances[rng.below(instances.len())], "pos": [k as f64 * 2.0, 7.0] })),
            5 => run("connect", json!({ "from": t1, "to": t2, "type": if k % 3 == 0 { "child" } else { "supports" }, "note": format!("说明 {k}") })),
            _ => run("batch", json!({ "commands": [
                { "name": "create", "args": { "title": format!("b{k}") } },
                { "name": "patch", "args": { "node": t1, "status": "confirmed" } },
            ] })).inspect(|_| titles.push(format!("b{k}"))),
        };
        // 做不了的（自己连自己、成环、重复关系、没改动）不算操作；存储出错不是"做不了"，直接失败。
        match r {
            Ok(out) => {
                if let Some(op) = out.get("op") {
                    ops.push(op.as_str().unwrap().to_string());
                }
            }
            Err(Error::Plan(_)) => {}
            Err(other) => panic!("第 {k} 步存储出错：{other}"),
        }
    }
    assert!(ops.len() > 40, "随机序列里成功的操作太少：{}", ops.len());
    assert_ne!(canon(&e.store().snapshot()), want);

    for op in ops.iter().rev() {
        run("undo", json!({ "ops": [op] })).unwrap();
    }
    assert_eq!(canon(&e.store().snapshot()), want);
    assert_eq!(files(&dir), want_files);
    drop(e);
    remove(dir);
}

#[test]
fn undo_conflicts_when_changed_later() {
    let dir = temp("undo-conflict");
    let e = engine(&dir);
    let ctx = Ctx::new(Actor::Cli);
    let run = |name: &str, args: Value| e.exec(name, args, &ctx);
    run("create", json!({ "title": "甲", "body": "0" })).unwrap();
    let op1 = run("patch", json!({ "node": "甲", "body": "1" })).unwrap()["op"].as_str().unwrap().to_string();
    let op2 = run("patch", json!({ "node": "甲", "body": "2" })).unwrap()["op"].as_str().unwrap().to_string();

    let err = run("undo", json!({ "ops": [op1] })).unwrap_err();
    assert!(matches!(&err, Error::Plan(m) if m.contains("冲突")), "{err}");
    // 先撤销后面的，前面的就能撤销了。
    run("undo", json!({ "ops": [op2] })).unwrap();
    run("undo", json!({ "ops": [op1] })).unwrap();
    assert_eq!(e.store().snapshot().nodes.values().next().unwrap().body, "0");
    drop(e);
    remove(dir);
}

/// 撤销再重做回到做完的状态；重做是一次新操作，自己也能撤销；同一次撤销不能重做两遍。
#[test]
fn redo_reapplies_and_can_be_undone() {
    let dir = temp("redo");
    let e = engine(&dir);
    let ctx = Ctx::new(Actor::Cli);
    let run = |name: &str, args: Value| e.exec(name, args, &ctx);
    run("create", json!({ "title": "甲", "body": "0" })).unwrap();
    let op = run("patch", json!({ "node": "甲", "body": "1" })).unwrap()["op"].as_str().unwrap().to_string();
    let body = || e.store().snapshot().nodes.values().next().unwrap().body.clone();
    run("undo", json!({ "ops": [op] })).unwrap();
    assert_eq!(body(), "0");
    let redo = run("redo", json!({ "ops": [op] })).unwrap()["op"].as_str().unwrap().to_string();
    assert_eq!(body(), "1");
    assert!(run("redo", json!({ "ops": [op] })).is_err());
    run("undo", json!({ "ops": [redo] })).unwrap();
    assert_eq!(body(), "0");
    drop(e);
    remove(dir);
}

/// batch 按顺序规划：同一批里先建、再放、再连线（"$N" 引用前面的结果），是一个操作，一次撤销全回去。
#[test]
fn batch_builds_on_earlier_steps_and_undoes_as_one() {
    let dir = temp("batch-seq");
    let e = engine(&dir);
    let ctx = Ctx::new(Actor::User);
    let before = canon(&e.store().snapshot());
    let out = e
        .exec(
            "batch",
            json!({ "commands": [
                { "name": "create", "args": { "title": "甲" } },
                { "name": "create", "args": { "title": "乙" } },
                { "name": "place", "args": { "node": "$0", "region": "main", "pos": [0.0, 0.0] } },
                { "name": "connect", "args": { "from": "$0", "to": "$1", "type": "child" } },
                { "name": "connect", "args": { "from": "$0", "to": "$1", "type": "supports" } },
            ] }),
            &ctx,
        )
        .unwrap();
    let snap = e.store().snapshot();
    assert_eq!(snap.instances.len(), 1);
    assert_eq!(snap.relations.len(), 2, "两条关系都落在同一篇笔记上（折成一条改动）");
    e.exec("undo", json!({ "ops": [out["op"]] }), &ctx).unwrap();
    assert_eq!(canon(&e.store().snapshot()), before);
    drop(e);
    remove(dir);
}

/// 命令权限只看命令自己的标记和调用方的 deny（design/commands.md 4.3）：顶层和 batch 每一步同一道，夹在 batch 里也绕不过；
/// raw（settle）、读存储的命令和 batch 自己不能放进 batch。被拒时一样东西都不写。
#[test]
fn batch_obeys_command_traits_and_deny() {
    let dir = temp("batch-deny");
    let e = engine(&dir);
    let rev = e.store().snapshot().rev;
    let ai = Ctx::new(Actor::Ai);
    let denied = Ctx { deny: vec!["create".into()], ..Ctx::new(Actor::Ai) };
    let batch = |steps: Value, ctx: &Ctx| e.exec("batch", json!({ "commands": steps }), ctx).unwrap_err().to_string();
    let create = json!({ "name": "create", "args": { "title": "甲" } });
    assert!(e.exec("undo", json!({ "ops": ["x"] }), &ai).unwrap_err().to_string().contains("用户本人"));
    assert!(batch(json!([create, { "name": "confirm_relation", "args": { "from": "$0", "to": "$0", "type": "supports" } }]), &ai).contains("用户本人"));
    assert!(batch(json!([create]), &denied).contains("create"));
    assert!(batch(json!([create, { "name": "settle", "args": {} }]), &Ctx::new(Actor::User)).contains("settle"));
    assert!(batch(json!([{ "name": "batch", "args": { "commands": [create] } }]), &Ctx::new(Actor::User)).contains("batch"));
    assert_eq!(e.store().snapshot().rev, rev);
    drop(e);
    remove(dir);
}

/// 成组撤销：同一篇笔记连改两次再整组撤销 = 一个操作、回到最初；整组重做 = 一个新操作；
/// 组里有一条撤不动（后来被别的操作改过）整组不动，不撤一半。
#[test]
fn group_undo_is_one_operation_and_all_or_nothing() {
    let dir = temp("group-undo");
    let e = engine(&dir);
    let ctx = Ctx::new(Actor::Cli);
    let run = |name: &str, args: Value| e.exec(name, args, &ctx);
    run("create", json!({ "title": "甲", "body": "0" })).unwrap();
    run("create", json!({ "title": "乙", "body": "0" })).unwrap();
    let id = |op: Value| op["op"].as_str().unwrap().to_string();
    let a1 = id(run("patch", json!({ "node": "甲", "body": "1" })).unwrap());
    let b1 = id(run("patch", json!({ "node": "乙", "body": "1" })).unwrap());
    let a2 = id(run("patch", json!({ "node": "甲", "body": "2" })).unwrap());
    let bodies = || {
        let s = e.store().snapshot();
        let mut v: Vec<_> = s.nodes.values().map(|n| (n.title.clone(), n.body.clone())).collect();
        v.sort();
        v
    };
    let rev = e.store().snapshot().rev;
    let group = vec![a1.clone(), b1.clone(), a2.clone()];
    run("undo", json!({ "ops": group })).unwrap();
    assert_eq!(bodies(), vec![("乙".into(), "0".into()), ("甲".into(), "0".into())]);
    assert_eq!(e.store().snapshot().rev, rev + 1, "整组撤销只写一个操作");
    let redo = id(run("redo", json!({ "ops": group })).unwrap());
    assert_eq!(bodies(), vec![("乙".into(), "1".into()), ("甲".into(), "2".into())]);
    // 后来乙又被改过：含乙那条的整组撤不动，甲也不能单独先回去。
    run("patch", json!({ "node": "乙", "body": "9" })).unwrap();
    assert!(run("undo", json!({ "ops": [redo.clone()] })).is_err());
    assert_eq!(bodies(), vec![("乙".into(), "9".into()), ("甲".into(), "2".into())], "失败不留半截");
    drop(e);
    remove(dir);
}
