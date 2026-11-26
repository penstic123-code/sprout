//! 工具出口的短编号（design/tokens.md 第 3、4 节）：结果里是 `#n`，传 `#n` 回去能找到同一张卡；
//! 另一个 Engine（另一个会话、MCP）和重开库以后，同一张卡还是同一个号。

use crate::common;

use std::sync::Arc;

use common::*;
use kb_command::{tool_call, Ctx, Engine, Settings};
use kb_domain::Actor;
use kb_store::Vault;
use serde_json::json;

fn open(dir: &std::path::Path) -> Engine {
    Engine::new(Arc::new(Vault::open(dir).unwrap()), Settings::load(None).unwrap())
}

#[test]
fn same_card_same_number_everywhere() {
    let dir = temp("short_id_tool");
    let ctx = Ctx::new(Actor::Ai);
    let engine = open(&dir);
    let created = tool_call(&engine, "create", json!({ "title": "甲", "body": "正文" }), &ctx).unwrap();
    let id = created.raw["id"].as_str().unwrap().to_string();
    let short = created.text.lines().find_map(|l| l.strip_prefix("id: ")).unwrap().to_string();
    assert!(short.starts_with('#'), "结果里是短编号：{}", created.text);
    assert!(!created.text.contains(&id));
    // 传短号回去：换回长 id 找到那张卡。
    let read = tool_call(&engine, "read", json!({ "node": short }), &ctx).unwrap();
    assert!(!read.text.contains(&id));
    assert!(read.text.contains(&format!("id: {short}")));
    drop(engine);
    // 重开库、另一个 Engine：同一个号。
    let again = tool_call(&open(&dir), "read", json!({ "node": "甲" }), &Ctx::new(Actor::Mcp)).unwrap();
    assert!(again.text.contains(&format!("id: {short}")));
    remove(dir);
}
