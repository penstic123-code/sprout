use kb_domain::{Block, Tokens};

use super::Parser;
use crate::{
    event::Status,
    local::{Event, Local, Parse},
};

#[test]
fn agy_sends_one_complete_user_message() {
    let text = "白板变化\n拆分选中的卡\n\n选中的卡「A」\n\"第一段\"\\第二段";
    let wire = Local::Gemini.message(text, false);
    assert!(wire.ends_with('\n'));
    assert_eq!(wire.lines().count(), 1);
    let value: serde_json::Value = serde_json::from_str(&wire).unwrap();
    assert_eq!(value, serde_json::json!({"event":"user","message":{"role":"user","content":text}}));
}

#[test]
fn agy_stream_events_and_mcp_tool_calls() {
    let mut p = Parser::default();
    let lines = [
        r#"{"event":"init","conversation_id":"9d04117b-50fc-47d3-9b98-813759f51316","init":{"model":"gemini-4-hydrogen-low"}}"#,
        r#"{"event":"step_update","step_update":{"step_index":4,"state":"ACTIVE","step_type":"tool","tool_name":"call_mcp_tool","tool_info":{"name":"call_mcp_tool","parameters":{"Arguments":{"limit":2},"ServerName":"sprout","ToolName":"list"}}}}"#,
        r#"{"event":"step_update","step_update":{"step_index":4,"state":"DONE","step_type":"tool","tool_name":"call_mcp_tool","tool_info":{"name":"call_mcp_tool","parameters":{"Arguments":{"limit":2},"ServerName":"sprout","ToolName":"list"},"output":"total: 163"}}}"#,
        r#"{"event":"step_update","step_update":{"step_index":5,"state":"ACTIVE","step_type":"agent_response","text_delta":"一共 "}}"#,
        r#"{"event":"step_update","step_update":{"step_index":5,"state":"DONE","step_type":"agent_response","text_delta":"163 张卡。"}}"#,
        r#"{"event":"result","result":{"conversation_id":"9d04117b-50fc-47d3-9b98-813759f51316","status":"SUCCESS","usage":{"input_tokens":15495,"output_tokens":410,"cache_read_tokens":17411}}}"#,
    ];
    let events: Vec<Event> = lines.into_iter().flat_map(|l| p.line(l)).collect();
    assert!(matches!(&events[0], Event::Init { session, model, connected: true } if session == "9d04117b-50fc-47d3-9b98-813759f51316" && model == "gemini-4-hydrogen-low"));
    let blocks: Vec<&Block> = events.iter().filter_map(|e| if let Event::Blocks(b) = e { Some(b) } else { None }).flatten().collect();
    assert_eq!(blocks.len(), 2);
    let Block::ToolUse { id, name, input } = blocks[0] else { panic!("应是工具调用") };
    assert_eq!((name.as_str(), input.as_str()), ("list", r#"{"limit":2}"#));
    assert!(matches!(blocks[1], Block::Text { text } if text == "一共 163 张卡。"));
    assert!(events.iter().any(|e| matches!(e, Event::Results(r) if matches!(&r[0], Block::ToolResult { id: rid, output, is_error: false } if rid == id && output == "total: 163"))));
    assert!(events.contains(&Event::Delta("一共 ".into())));
    assert!(events.contains(&Event::Usage(Tokens { input: 15495, cache_write: 0, cache_read: 17411, output: 410 })));
    assert_eq!(events.last(), Some(&Event::End { failed: None }));
}

#[test]
fn agy_failure_classification() {
    let mut p = Parser::default();
    assert_eq!(
        p.line(r#"{"event":"result","result":{"status":"ERROR","error":"quota exceeded"}}"#),
        vec![Event::End { failed: Some(Status::CliLimit(Local::Gemini)) }]
    );
    assert_eq!(
        p.line(r#"{"event":"result","result":{"status":"ERROR","error":"401 Unauthorized"}}"#),
        vec![Event::End { failed: Some(Status::CliLogin(Local::Gemini)) }]
    );
}
