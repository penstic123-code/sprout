//! 历史回放（design/data.md 3.4）：倒放后的白板必须和当时记下的逐项相等；100 条操作、2000 节点半秒内算出。

mod common;

use std::{sync::Arc, time::Instant};

use common::*;
use kb_command::{Ctx, Engine};
use kb_domain::{region_view, Actor, Change, Id, Instance, Region, RelationKind, Store};
use kb_store::Vault;
use serde_json::{json, Value};

/// 缓存按（区域，版本）记，同一进程里两个库的区域 id 不能一样（真实的库里 id 是 ULID，不会撞）。
const R: u128 = 9001;
const R_BIG: u128 = 9002;

fn region(r: u128, name: &str) -> Region {
    Region { id: Id(r), name: name.into(), bounds: [0.0, 0.0, 800.0, 600.0], style: None, page: None }
}

fn inst(r: u128, i: u128, node: u128) -> Instance {
    Instance { id: Id(5000 + i), node: Id(node), region: Id(r), parent: None, pos: [i as f64, 2.0 * i as f64], size: None, style: None, pad: None, z: None }
}

/// 白板 R 在快照里的样子，规范化（关系排序）后可以直接比较。
fn view(s: &kb_domain::Snapshot, r: u128) -> Value {
    let mut v = serde_json::to_value(region_view(s, Id(r)).unwrap()).unwrap();
    let rels = v["relations"].as_array_mut().unwrap();
    rels.sort_by_key(|r| r.to_string());
    v
}

fn engine_view(e: &Engine, r: u128, rev: u64) -> Value {
    let mut v = e.exec("read_canvas", json!({ "canvas_id": Id(r).to_string(), "rev": rev }), &Ctx::new(Actor::Cli)).unwrap();
    v.as_object_mut().unwrap().remove("rev");
    v.as_object_mut().unwrap().remove("canvas_id");
    v["relations"].as_array_mut().unwrap().sort_by_key(|r| r.to_string());
    v
}

#[test]
fn rewind_matches_recorded_state() {
    let dir = temp("replay");
    let vault = Arc::new(Vault::open(&dir).unwrap());
    let apply = |name: &str, changes: Vec<Change>| vault.apply(op(name, changes)).unwrap();

    apply("r", vec![Change::Region { before: None, after: Some(region(R, "一")) }]);
    for i in 1..=20u128 {
        let rel = if i > 1 { vec![(RelationKind::Semantic("supports".into()), i - 1)] } else { vec![] };
        apply(&format!("c{i}"), vec![create(note(i, &format!("T{i}"), &format!("正文 {i}"), rel)), Change::Instance { before: None, after: Some(inst(R, i, i)) }]);
    }
    let mid = vault.snapshot().rev;
    let expected = view(&vault.snapshot(), R);

    // 改正文、移动、删除（卡和实例）、改区域名、新建并连线：都发生在 mid 之后。
    for step in 0..30u128 {
        let s = vault.snapshot();
        let id = 1 + step % 20;
        match step % 5 {
            0 => {
                if let Some(n) = s.nodes.get(&Id(id)) {
                    let before = kb_command_note(&s, id);
                    let mut after = before.clone();
                    after.node.body = format!("{} 改{step}", n.body);
                    apply(&format!("p{step}"), vec![Change::Note { before: Some(before), after: Some(after) }]);
                }
            }
            1 => {
                if let Some(i) = s.instances.iter().find(|i| i.node == Id(id)).cloned() {
                    let mut after = i.clone();
                    after.pos = [-(step as f64), 7.5];
                    apply(&format!("m{step}"), vec![Change::Instance { before: Some(i), after: Some(after) }]);
                }
            }
            2 if step % 10 == 2 => {
                if let Some(i) = s.instances.iter().find(|i| i.node == Id(id)).cloned() {
                    let n = kb_command_note(&s, id);
                    apply(&format!("d{step}"), vec![Change::Instance { before: Some(i), after: None }, Change::Note { before: Some(n), after: None }]);
                }
            }
            3 => {
                let before = s.regions[&Id(R)].clone();
                apply(&format!("g{step}"), vec![Change::Region { before: Some(before), after: Some(region(R, &format!("名{step}"))) }]);
            }
            _ => {
                let n = 100 + step;
                apply(&format!("n{step}"), vec![create(note(n, &format!("N{n}"), "新", vec![(RelationKind::Semantic("supports".into()), 5)])), Change::Instance { before: None, after: Some(inst(R, n, n)) }]);
            }
        }
    }
    let now = vault.snapshot();
    assert!(now.rev > mid + 20);
    assert_ne!(view(&now, R), expected);

    // 直接倒放，和命令（带缓存）两条路径都要等于当时记下的。
    let ops: Vec<_> = vault.ops_after(mid).unwrap();
    assert_eq!(view(&kb_domain::rewind(&now, &ops, mid), R), expected);
    let e = Engine::new(vault.clone(), kb_command::Settings::load(None).unwrap());
    assert_eq!(engine_view(&e, R, mid), expected);
    assert_eq!(engine_view(&e, R, mid), expected, "第二次走缓存");
}

fn kb_command_note(s: &kb_domain::Snapshot, id: u128) -> kb_domain::Note {
    let relations = s.relations.iter().filter(|r| r.from == Id(id) && matches!(r.kind, RelationKind::Semantic(_))).cloned().collect();
    kb_domain::Note { node: s.nodes[&Id(id)].clone(), relations, props: vec![] }
}

#[test]
fn rewind_100_ops_in_2000_nodes_is_fast() {
    let dir = temp("replay-big");
    let vault = Arc::new(Vault::open(&dir).unwrap());
    vault.apply(op("r", vec![Change::Region { before: None, after: Some(region(R_BIG, "大")) }])).unwrap();
    for chunk in 0..20u128 {
        let changes = (1..=100u128)
            .map(|k| chunk * 100 + k)
            .flat_map(|i| {
                let body = format!("第 {i} 篇。{}", "文字".repeat(100));
                let ins = (i % 3 == 0).then(|| Change::Instance { before: None, after: Some(inst(R_BIG, i, i)) });
                [Some(create(note(i, &format!("N{i}"), &body, vec![]))), ins].into_iter().flatten()
            })
            .collect();
        vault.apply(op(&format!("b{chunk}"), changes)).unwrap();
    }
    assert_eq!(vault.snapshot().nodes.len(), 2000);
    let mid = vault.snapshot().rev;
    let expected = view(&vault.snapshot(), R_BIG);
    for k in 0..100u128 {
        let s = vault.snapshot();
        let i = s.instances[(k as usize) % s.instances.len()].clone();
        let mut after = i.clone();
        after.pos = [k as f64, -1.0];
        vault.apply(op(&format!("mv{k}"), vec![Change::Instance { before: Some(i), after: Some(after) }])).unwrap();
    }
    let e = Engine::new(vault.clone(), kb_command::Settings::load(None).unwrap());
    let t = Instant::now();
    let got = engine_view(&e, R_BIG, mid);
    let cold = t.elapsed();
    let t = Instant::now();
    engine_view(&e, R_BIG, mid);
    println!("回放 100 条操作（2000 节点）：{cold:?}；缓存命中：{:?}", t.elapsed());
    assert_eq!(got, expected);
    assert!(cold.as_millis() < 500, "太慢：{cold:?}");
}

/// 框的样式（覆盖文本里的框皮肤、单独一列的留白档）和 move 带的尺寸：一个 batch 一次撤销全回去，
/// 重做后重开库还在（pad 列走 SQLite 往返，老库经 schema.rs 加列）。
#[test]
fn frame_style_pad_and_size_undo() {
    let dir = temp("frame_style");
    let vault = Arc::new(Vault::open(&dir).unwrap());
    vault.apply(op("r", vec![Change::Region { before: None, after: Some(region(9003, "框")) }])).unwrap();
    vault.apply(op("c", vec![create(note(1, "T1", "", vec![])), Change::Instance { before: None, after: Some(inst(9003, 1, 1)) }])).unwrap();
    let e = Engine::new(vault.clone(), kb_command::Settings::load(None).unwrap());
    let ctx = Ctx::new(Actor::Cli);
    let id = Id(5001);
    let steps = json!([
        { "name": "style", "args": { "target": id, "style": "frame = \"rule\"", "pad": 1 } },
        { "name": "move", "args": { "instance": id, "pos": [1.0, 2.0], "size": [300.0, 200.0] } },
    ]);
    let done = e.exec("batch", json!({ "commands": steps }), &ctx).unwrap();
    let op_id = done["op"].as_str().unwrap().to_string();
    let changed = |v: &Vault| v.snapshot().instance(id).map(|i| (i.style.clone(), i.pad, i.size)).unwrap();
    let want = (Some("frame = \"rule\"".to_string()), Some(1), Some([300.0, 200.0]));
    assert_eq!(changed(&vault), want);
    e.exec("undo", json!({ "ops": [op_id] }), &ctx).unwrap();
    assert_eq!(changed(&vault), (None, None, None));
    e.exec("redo", json!({ "ops": [op_id] }), &ctx).unwrap();
    drop(e);
    drop(vault);
    let reopened = Vault::open(&dir).unwrap();
    assert_eq!(changed(&reopened), want);
}
