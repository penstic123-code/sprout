//! batch 的 `$N` 只替换 ID 字段：标题、正文正好写 `$100` 的卡是它自己的意思（回归）。

use std::sync::Arc;

use kb_command::{Ctx, Engine};
use kb_domain::Actor;
use kb_store::Vault;
use serde_json::json;

use crate::common;

#[test]
fn dollar_in_title_is_not_a_step_reference() {
    let dir = common::temp("batch-dollar");
    let e = Engine::new(Arc::new(Vault::open(&dir).unwrap()), kb_command::Settings::load(None).unwrap());
    let ctx = Ctx::new(Actor::Cli);
    let args = json!({ "commands": [
        { "name": "create", "args": { "title": "$100", "body": "$0" } },
        { "name": "place", "args": { "node": "$0", "region": "main", "pos": [0.0, 0.0] } },
    ] });
    e.exec("batch", args, &ctx).unwrap();
    let snap = e.store().snapshot();
    let card = snap.nodes.values().find(|n| n.title == "$100").expect("标题原样");
    assert_eq!(card.body, "$0", "正文原样");
    assert!(snap.instances.iter().any(|i| i.node == card.id), "node 字段的 $0 换成了第 0 步的 id");
    drop(e);
    common::remove(dir);
}
