//! 流的解析：对着真跑录下的样本（codex-cli 0.169.0，实验库的假卡片）。起进程、落库在 local/ 和 kb-cli 的测试里走。

use kb_domain::{Block, Tokens};

use super::Parser;
use crate::{
    event::Status,
    local::{Event, Local, Parse},
};

#[test]
fn recorded_stream_becomes_events() {
    let mut parser = Parser::default();
    let events: Vec<Event> = include_str!("stream_sample.jsonl").lines().flat_map(|l| parser.line(l)).collect();
    assert!(matches!(&events[0], Event::Init { session, connected: true, .. } if session == "01a235d3-a40c-73a3-905a-fe0bfa65b73b"));
    let blocks: Vec<&Block> = events.iter().filter_map(|e| if let Event::Blocks(b) = e { Some(b) } else { None }).flatten().collect();
    // 调用只发一次（开始时），完成时只发结果；思考摘要不算话。
    assert_eq!(blocks.len(), 2);
    let Block::ToolUse { id: call, name, input } = blocks[0] else { panic!("第一块应是调用") };
    assert_eq!((name.as_str(), input.as_str()), ("list", r#"{"limit":3}"#));
    let said = "读书 · 语义缩放 草稿 0  \n读书 · 语义缩放 要点 1  \n读书 · 语义缩放 问题 2";
    assert!(matches!(blocks[1], Block::Text { text } if text == said));
    assert!(events.iter().any(|e| matches!(e, Event::Results(r) if matches!(&r[0], Block::ToolResult { id, output, is_error: false } if id == call && output.ends_with("total: 12")))));
    assert!(events.contains(&Event::Delta(said.into())));
    assert!(events.contains(&Event::Usage(Tokens { input: 64130 - 44032, cache_write: 0, cache_read: 44032, output: 144 })));
    assert_eq!(events.last(), Some(&Event::End { failed: None }));
}

#[test]
fn failures_and_refused_calls() {
    let mut p = Parser::default();
    let denied = r#"{"type":"item.completed","item":{"id":"item_0","type":"mcp_tool_call","server":"knowledge","tool":"list","arguments":{},"result":null,"error":{"message":"不让调"},"status":"failed"}}"#;
    let ev = p.line(denied);
    assert!(matches!(&ev[1], Event::Results(r) if matches!(&r[0], Block::ToolResult { output, is_error: true, .. } if output == "不让调")));
    assert!(p.line(r#"{"type":"error","message":"You've hit your usage limit."}"#).is_empty());
    assert_eq!(p.line(r#"{"type":"turn.failed","error":{}}"#), vec![Event::End { failed: Some(Status::CliLimit(Local::Codex)) }]);
    assert_eq!(p.line(r#"{"type":"turn.failed","error":{"message":"Not logged in. Run codex login"}}"#), vec![Event::End { failed: Some(Status::CliLogin(Local::Codex)) }]);
}
