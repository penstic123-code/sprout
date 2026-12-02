//! 流的解析：对着真跑录下的样本（内容换过）。起进程、落库、撤销在 kb-cli 的 claude_code 测试里用假 CLI 走。

use kb_domain::{Block, Tokens};

use super::Parser;
use crate::{
    event::Status,
    local::{failure, Event, Local, Parse},
};

#[test]
fn recorded_stream_becomes_events() {
    let mut parser = Parser::default();
    let events: Vec<Event> = include_str!("stream_sample.jsonl").lines().flat_map(|l| parser.line(l)).collect();
    assert!(matches!(&events[0], Event::Init { model, connected: true, .. } if model == "claude-haiku-5-5"));
    let blocks: Vec<&Block> = events.iter().filter_map(|e| if let Event::Blocks(b) = e { Some(b) } else { None }).flatten().collect();
    assert!(matches!(blocks[0], Block::ToolUse { name, input, .. } if name == "board_summary" && input == "{}"));
    assert!(matches!(blocks[1], Block::Text { text } if text == "这块白板叫「样本」。"));
    assert!(events.iter().any(|e| matches!(e, Event::Results(r) if matches!(&r[0], Block::ToolResult { output, is_error: false, .. } if output == "当前白板：样本"))));
    let said: String = events.iter().filter_map(|e| if let Event::Delta(t) = e { Some(t.as_str()) } else { None }).collect();
    assert_eq!(said, "这块白板叫「样本」。");
    // 两次模型请求各记一次用量，数是那次请求最后报的。
    let used: Vec<&Tokens> = events.iter().filter_map(|e| if let Event::Usage(t) = e { Some(t) } else { None }).collect();
    assert_eq!(used.len(), 2);
    assert_eq!(*used[1], Tokens { input: 2, cache_write: 670, cache_read: 17586, output: 60 });
    assert_eq!(events.last(), Some(&Event::End { failed: None }));
}

#[test]
fn failures_are_told_apart() {
    let c = Local::ClaudeCode;
    assert_eq!(failure(c, Some("authentication_failed"), false, ""), Status::CliLogin(c));
    assert_eq!(failure(c, None, false, "Not logged in · Please run /login"), Status::CliLogin(c));
    assert_eq!(failure(c, None, true, "x"), Status::CliLimit(c));
    assert_eq!(failure(c, None, false, "Claude AI usage limit reached|1796126400"), Status::CliLimit(c));
    assert_eq!(failure(c, None, false, "boom"), Status::Failed("boom".into()));
}
