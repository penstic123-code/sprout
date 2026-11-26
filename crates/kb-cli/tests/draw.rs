//! AI 画画（design/ink.md）：假模型用 draw 画框、带手写字的箭头、贴纸；三笔都是普通笔迹，跟着卡（fit），
//! 重开知识库还在（往返），逐条撤销后白板上没有笔迹。放在 kb-cli 里是因为只有这里同时接着 kb-ai、命令层和存储。

use std::sync::{atomic::AtomicBool, Arc};

mod common;
use common::{remove, temp};

use kb_ai::{providers::Fake, Chat, Settings, Status};
use kb_command::{Ctx, Engine};
use kb_domain::{Actor, Block};
use kb_store::Vault;
use serde_json::json;

#[test]
fn ai_draw_round_trips_and_undoes() {
    let dir = temp("draw");
    let open = || Arc::new(Engine::new(Arc::new(Vault::open(&dir).unwrap()), kb_command::Settings::load(None).unwrap()));
    let engine = open();
    let settings = Settings::load(Some(&dir)).unwrap();
    let chat = Chat::new(engine.clone(), Arc::new(Fake::draw()), Arc::new(Fake::new(vec![])), &settings).unwrap();
    let session = chat.new_session("测试").unwrap();
    let status = chat.run(session, None, "帮我把重点标出来", &AtomicBool::new(false), &mut |_| {});
    assert_eq!(status, Status::Finished);

    // 每条 draw 的工具结果里有 op，撤销靠它。
    let ops: Vec<String> = engine.store().messages(session).unwrap().iter().flat_map(|m| m.blocks.clone()).filter_map(|b| match b {
        Block::ToolResult { output, is_error: false, .. } if output.lines().any(|l| l.starts_with("stroke: ")) => output.lines().find_map(|l| l.strip_prefix("op: ")).map(String::from),
        _ => None,
    }).collect();
    assert_eq!(ops.len(), 3);
    drop(chat);
    drop(engine);

    // 往返：重开知识库，三笔还在，样子的选项都留着。
    let engine = open();
    let snap = engine.store().snapshot();
    assert_eq!(snap.strokes.len(), 3);
    assert!(snap.strokes.values().all(|s| s.fit && !s.members.is_empty()));
    assert!(snap.strokes.values().any(|s| s.arrow && s.label.as_deref() == Some("看这个例子") && s.color.as_deref() == Some("coral")));
    assert!(snap.strokes.values().any(|s| s.deco.as_deref() == Some("star")));

    let ctx = Ctx::new(Actor::User);
    for op in ops.iter().rev() {
        kb_command::tool_call(&engine, "undo", json!({ "op": op }), &ctx).unwrap();
    }
    assert!(engine.store().snapshot().strokes.is_empty());
    drop(engine);
    remove(dir);
}
