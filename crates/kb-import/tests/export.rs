//! 往返：临时文件夹里造一个小库（双链、附件、属性、一块带框和连线的白板）→ 导出 → 用 kb-import 导进一个新库
//! → 笔记、双链、附件、id 都在；.canvas 能当 JSON 读、引用的 .md 都在、框把子项围住、连线两头都在。

use std::{collections::HashMap, fs, path::PathBuf, sync::Arc};

use kb_command::{Ctx, Engine, Settings as CmdSettings};
use kb_domain::{Actor, Import, Status, Store};
use kb_import::{export, Cancel, Job};
use kb_store::Vault;
use serde_json::{json, Value};

fn temp(name: &str) -> PathBuf {
    let d = std::env::temp_dir().join(format!("kb-export-{}-{name}", std::process::id()));
    let _ = fs::remove_dir_all(&d);
    fs::create_dir_all(&d).unwrap();
    d
}

fn exec(e: &Engine, name: &str, args: Value) -> Value {
    e.exec(name, args, &Ctx::new(Actor::Cli)).unwrap_or_else(|err| panic!("{name}：{err}"))
}

#[test]
fn export_round_trip() {
    let (dir, scratch) = (temp("vault"), temp("scratch"));
    let store = Arc::new(Vault::open(&dir).unwrap());
    let settings = CmdSettings::load(None).unwrap();
    let geometry = settings.space.geometry();
    let engine = Engine::new(store.clone(), settings);

    fs::write(scratch.join("cup.png"), b"\x89PNG fake").unwrap();
    let cup = store.import_file(Import::Path(&scratch.join("cup.png"))).unwrap();
    let a = exec(&engine, "create", json!({ "title": "甲", "body": format!("见 [[乙]] 和 [[乙#小节|那篇]]。\n\n![](<../files/{cup}>)\n"), "aliases": ["A"] }))["id"].as_str().unwrap().to_string();
    let b = exec(&engine, "create", json!({ "title": "乙", "body": "乙的正文\n" }))["id"].as_str().unwrap().to_string();
    let hub = exec(&engine, "create", json!({ "title": "框", "body": "" }))["id"].as_str().unwrap().to_string();
    exec(&engine, "set_property", json!({ "node": a, "key": "tags", "value": "读书" }));
    exec(&engine, "connect", json!({ "from": a, "to": b, "type": "supports", "note": "佐证" }));

    let frame = exec(&engine, "place", json!({ "node": hub, "region": "书房", "new": true, "pos": [0.0, 0.0] }))["instance"].as_str().unwrap().to_string();
    exec(&engine, "place", json!({ "node": a, "region": "书房", "new": true, "pos": [-200.0, 0.0], "parent": frame }));
    exec(&engine, "place", json!({ "node": b, "region": "书房", "new": true, "pos": [200.0, 0.0], "parent": frame }));
    exec(&engine, "style", json!({ "target": frame, "style": "tint = \"sage\"" }));
    let ids: Vec<String> = store.snapshot().nodes.keys().map(|i| i.to_string()).collect();

    // 不能导到库里；导到空文件夹。
    let job = |out: PathBuf| export::Job { store: store.clone(), vault: dir.clone(), out, notes: true, boards: true, geometry, settings: export::Settings::load(None).unwrap() };
    assert!(export::run(&job(dir.join("out")), &Cancel::default(), &mut |_| {}).is_err());
    assert!(!dir.join("out").exists(), "拒绝时不在库里留文件夹");
    let out = temp("out").join("导出");
    let mut last = None;
    let r = export::run(&job(out.clone()), &Cancel::default(), &mut |e| last = Some(e)).unwrap();
    assert_eq!((r.notes, r.files, r.boards, r.missing.len(), r.cancelled), (3, 1, 1, 0, false));
    assert_eq!(last, Some(export::Event::Progress { done: 4, total: 4 }));

    let a_md = fs::read_to_string(out.join("notes/甲.md")).unwrap();
    assert!(a_md.starts_with(&format!("---\nid: {a}\naliases: [\"A\"]\n")), "{a_md}");
    assert!(!a_md.contains("status:") && !a_md.contains("relations:"), "内部字段不导：{a_md}");
    assert!(out.join("files").join(&cup).is_file());

    // .canvas：JSON、file 节点指向导出的 .md、框是 group 且围住子项、连线两头都在、框涂了色。
    let canvas: Value = serde_json::from_str(&fs::read_to_string(out.join("boards/书房.canvas")).unwrap()).unwrap();
    let nodes = canvas["nodes"].as_array().unwrap();
    let by_id: HashMap<&str, &Value> = nodes.iter().map(|n| (n["id"].as_str().unwrap(), n)).collect();
    let group = nodes.iter().find(|n| n["type"] == "group").expect("框是 group");
    assert_eq!((group["label"].as_str(), group["color"].as_str()), (Some("框"), Some("4")));
    assert_eq!(nodes[0]["type"], "group", "框在子项下面");
    let rect = |n: &Value| ["x", "y", "width", "height"].map(|k| n[k].as_i64().unwrap());
    let g = rect(group);
    for n in nodes.iter().filter(|n| n["type"] == "file") {
        assert!(out.join(n["file"].as_str().unwrap()).is_file(), "{n}");
        let c = rect(n);
        assert!(c[0] >= g[0] && c[1] >= g[1] && c[0] + c[2] <= g[0] + g[2] && c[1] + c[3] <= g[1] + g[3], "子项在框里：{n} / {group}");
        assert_eq!((c[2], c[3]), (geometry.slot[0] as i64, geometry.slot[1] as i64), "卡保持原大");
    }
    let edges = canvas["edges"].as_array().unwrap();
    assert_eq!(edges.len(), 2, "甲→乙的双链引用和语义关系各一条；包含关系不画线：{edges:?}");
    assert!(edges.iter().any(|e| e["label"] == "佐证"), "语义关系的批注当标签");
    for e in edges {
        for end in ["fromNode", "toNode"] {
            assert!(by_id.contains_key(e[end].as_str().unwrap()));
        }
    }

    // 导回一个新库：同样的笔记（id 保留）、双链、附件、属性。
    let dir2 = temp("vault2");
    let store2 = Arc::new(Vault::open(&dir2).unwrap());
    let engine2 = Engine::new(store2.clone(), CmdSettings::load(None).unwrap());
    let back = Job { store: store2.clone(), sources: vec![out.clone()], status: Status::Confirmed, settings: kb_import::Settings::load(None).unwrap() };
    let mut submit = |args, op| engine2.exec("batch", args, &Ctx { op, ..Ctx::new(Actor::Cli) }).map_err(|e| e.to_string());
    let rep = kb_import::run(&back, &mut submit, &Cancel::default(), &mut |_| {}).unwrap();
    assert_eq!((rep.created, rep.failed), (3, None));
    let snap = store2.snapshot();
    let mut got: Vec<String> = snap.nodes.keys().map(|i| i.to_string()).collect();
    let mut want = ids.clone();
    (got.sort(), want.sort());
    assert_eq!(got, want, "id 原样回来");
    let a2 = &snap.nodes[&a.parse().unwrap()];
    assert_eq!((a2.title.as_str(), a2.aliases.as_slice()), ("甲", ["A".to_string()].as_slice()));
    let a1 = &store.snapshot().nodes[&a.parse().unwrap()];
    assert_eq!(a2.body, a1.body, "正文（双链、附件链接）一字不差");
    assert!(dir2.join("files").join(&cup).is_file(), "附件跟着回来");
    assert!(snap.props[&a2.id].iter().any(|(k, v)| k == "tags" && v.contains("读书")));
}

/// 同名卡的文件名按"谁先写下"分，不是按 id 排：后写的卡 id 反而小，导出的文件名和双链仍和库里一致。
#[test]
fn export_uses_real_file_names() {
    let dir = temp("vault-names");
    let store = Arc::new(Vault::open(&dir).unwrap());
    let settings = CmdSettings::load(None).unwrap();
    let geometry = settings.space.geometry();
    let engine = Engine::new(store.clone(), settings);
    let (late, early) = ("01ARZ3NDEKTSV4RRFFQ69G5FAV", "01ARZ3NDEKTSV4RRFFQ69G5FAA");
    exec(&engine, "create", json!({ "id": late, "title": "同名", "body": "先写的\n" }));
    exec(&engine, "create", json!({ "id": early, "title": "同名", "body": "后写的\n" }));
    exec(&engine, "create", json!({ "title": "读者", "body": "见 [[同名 2]]。\n" }));
    assert!(dir.join("notes/同名 2.md").is_file(), "库里后写的叫「同名 2」");

    let out = temp("out-names").join("导出");
    let job = export::Job { store: store.clone(), vault: dir.clone(), out: out.clone(), notes: true, boards: false, geometry, settings: export::Settings::load(None).unwrap() };
    export::run(&job, &Cancel::default(), &mut |_| {}).unwrap();
    assert!(fs::read_to_string(out.join("notes/同名.md")).unwrap().contains(late));
    assert!(fs::read_to_string(out.join("notes/同名 2.md")).unwrap().contains(early));
    assert!(fs::read_to_string(out.join("notes/读者.md")).unwrap().contains("[[同名 2]]"), "双链仍指向后写的那张");
}
