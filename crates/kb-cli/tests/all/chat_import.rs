//! 别的 AI 的对话导入（design/inbox.md 5.3）：ChatGPT 和 Claude.ai 的导出各一份（内容是编的）→ 每段对话一张草稿卡、原文件留在 files/；
//! 再导一次不翻倍；整次导入一次撤销；整理（假模型）把对话当材料；摘录指回某一轮。

use std::{fs, path::Path, sync::Arc};

use crate::common;

use kb_ai::{organize, providers::FakeOrganize, Settings};
use kb_command::{Ctx, Engine};
use kb_domain::{excerpt, Actor, Excerpt, Status};
use kb_import::{Cancel, Job, Report};
use kb_store::Vault;
use serde_json::json;

/// 第一段对话里第 2 轮答过两次，当前那一支是"浇透再等干"。
const CHATGPT: &str = r#"[
 {"title":"阳台种菜","create_time":1731000000.0,"current_node":"a1b","mapping":{
  "r":{"id":"r","message":null,"parent":null,"children":["s"]},
  "s":{"id":"s","message":{"author":{"role":"system"},"content":{"content_type":"text","parts":[""]}},"parent":"r","children":["u1"]},
  "u1":{"id":"u1","message":{"author":{"role":"user"},"content":{"content_type":"text","parts":["朝北的阳台能种什么菜？"]}},"parent":"s","children":["a1","a1b"]},
  "a1":{"id":"a1","message":{"author":{"role":"assistant"},"content":{"content_type":"text","parts":["被换掉的回答"]}},"parent":"u1","children":[]},
  "a1b":{"id":"a1b","message":{"author":{"role":"assistant"},"content":{"content_type":"text","parts":["耐阴的叶菜：生菜、菠菜、薄荷。浇透再等干。"]}},"parent":"u1","children":[]}}},
 {"title":"番茄为什么裂果","create_time":1731100000.0,"current_node":"a","mapping":{
  "u":{"id":"u","message":{"author":{"role":"user"},"content":{"content_type":"multimodal_text","parts":[{"asset_pointer":"file-x"},"番茄裂开了怎么回事？"]}},"parent":null,"children":["a"]},
  "a":{"id":"a","message":{"author":{"role":"assistant"},"content":{"content_type":"text","parts":["多半是干了很久又一下浇太多水。"]}},"parent":"u","children":[]}}}
]"#;

const CLAUDE: &str = r#"[
 {"uuid":"c1","name":"浇水的节奏","created_at":"2024-11-09T08:30:00.000000Z","chat_messages":[
  {"sender":"human","text":"多久浇一次水？","content":[{"type":"text","text":"多久浇一次水？"}]},
  {"sender":"assistant","text":"","content":[{"type":"text","text":"看土：表层两指干了再浇，一次浇透。"}]},
  {"sender":"human","text":"夏天呢？","content":[]}]}
]"#;

fn import(engine: &Engine, store: &Arc<Vault>, sources: &[&Path]) -> Result<Report, String> {
    let job = Job { store: store.clone(), sources: sources.iter().map(|p| p.to_path_buf()).collect(), status: Status::Confirmed, settings: kb_import::Settings::load(None).unwrap() };
    let mut submit = |args, op| engine.exec("batch", args, &Ctx { op, ..Ctx::new(Actor::Cli) }).map_err(|e| e.to_string());
    kb_import::run(&job, &mut submit, &Cancel::default(), &mut |_| {})
}

fn card(snap: &kb_domain::Snapshot, t: &str) -> kb_domain::Node {
    snap.nodes.values().find(|n| n.title == t).unwrap_or_else(|| panic!("没有「{t}」")).clone()
}

#[test]
fn chats_import_cite_and_undo() {
    let (src, dir) = (common::temp("chat-src"), common::temp("chat-vault"));
    fs::create_dir_all(src.join("claude")).unwrap();
    let (gpt, cl, bad) = (src.join("conversations.json"), src.join("claude/conversations.json"), src.join("别的.json"));
    fs::write(&gpt, CHATGPT).unwrap();
    fs::write(&cl, CLAUDE).unwrap();
    fs::write(&bad, r#"{"x":1}"#).unwrap();
    let vault = Arc::new(Vault::open(&dir).unwrap());
    let engine = Arc::new(Engine::new(vault.clone(), kb_command::Settings::load(None).unwrap()));
    let user = Ctx::new(Actor::User);

    // 认不出的 JSON 单独导入就报错（投递口里的因此留在原处）。
    assert!(import(&engine, &vault, &[&bad]).is_err());
    let r = import(&engine, &vault, &[&gpt, &cl]).unwrap();
    assert_eq!((r.created, r.skipped), (3, 0));
    let snap = engine.store().snapshot();
    let (a, b, c) = (card(&snap, "阳台种菜"), card(&snap, "番茄为什么裂果"), card(&snap, "浇水的节奏"));
    assert!([&a, &b, &c].iter().all(|n| n.status == Status::Draft));
    assert!(a.body.starts_with("## 1 · 我\n\n朝北的阳台能种什么菜？\n\n## 2 · ChatGPT\n\n耐阴的叶菜") && !a.body.contains("被换掉"));
    assert!(c.body.contains("## 3 · 我\n\n夏天呢？") && c.body.contains("(<../files/conversations"));
    assert!(dir.join("files/conversations.json").exists());

    // 再导一次：全部认出已在库里。
    assert_eq!(import(&engine, &vault, &[&src]).unwrap().created, 0);

    // 整次导入一次撤销：对话卡没了，files/ 里的原文件留着；再导回来接着用。
    for op in r.ops.iter().rev() {
        engine.exec("undo", json!({ "ops": [op] }), &user).unwrap();
    }
    assert!(!engine.store().snapshot().nodes.contains_key(&c.id) && dir.join("files/conversations.json").exists());
    assert_eq!(import(&engine, &vault, &[&gpt, &cl]).unwrap().created, 3);
    let snap = engine.store().snapshot();
    let (a, c) = (card(&snap, "阳台种菜"), card(&snap, "浇水的节奏"));

    // 整理把导入的对话当材料（假模型把开场白里的草稿都转正）。
    let settings = Settings::load(Some(&dir)).unwrap();
    organize(engine.clone(), Arc::new(FakeOrganize), Arc::new(FakeOrganize), &settings, &dir, &std::sync::atomic::AtomicBool::new(false)).unwrap();
    assert_eq!(engine.store().snapshot().nodes[&a.id].status, Status::Confirmed);

    // 从两段对话各摘一段（整理用的同一个命令）：指回那一轮；没有的轮次不收。
    let ai = Ctx::new(Actor::Ai);
    let x = engine.exec("excerpt", json!({ "book": a.id.to_string(), "turn": 2, "text": "浇透再等干。" }), &ai).unwrap();
    engine.exec("excerpt", json!({ "book": c.id.to_string(), "turn": 2, "text": "一次浇透。" }), &ai).unwrap();
    assert!(engine.exec("excerpt", json!({ "book": a.id.to_string(), "turn": 9, "text": "无" }), &ai).is_err());
    let snap = engine.store().snapshot();
    let id = x["id"].as_str().unwrap().parse().unwrap();
    assert_eq!(snap.nodes[&id].title, "阳台种菜 #2");
    assert_eq!(Excerpt::of(&snap.props[&id]).and_then(|e| e.turn), Some(2));
    assert!(snap.relations.iter().any(|r| r.from == id && r.to == a.id && r.kind == kb_domain::RelationKind::Semantic(excerpt::RELATION.into())));

    drop((engine, vault));
    common::remove(dir);
    common::remove(src);
}
