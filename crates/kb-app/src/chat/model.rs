//! 聊天栏显示什么：存着的消息和流式事件都变成同一种条目（用户的话、AI 的文字、工具调用一行、嵌入的白板、状态一行）。
//! 只是规则，不画；画在 view.rs。

use kb_ai::{SessionEvent, Status};
use kb_domain::{Block, Id, Message, Role};
use serde_json::Value;

#[derive(Clone, Debug, PartialEq)]
pub enum Entry {
    User(String),
    Ai(String),
    /// 工具调用、结束状态：一行淡字。
    Faint(String),
    Canvas { region: Id, rev: u64 },
    /// 组件卡（ComponentRef，进度、关系白板……）：组件 id + 当时的版本 + kind（排版要先知道高度）。
    Component { component: Id, rev: u64, kind: String },
    /// 整理留下的待确认（消息 id、第几块）：一句话 + 确认按钮。`members` 是新主题的成员卡（只有 propose_topic 有），白板拿它圈虚线框。
    Proposal { message: Id, index: usize, label: String, accepted: bool, declined: bool, members: Vec<Id> },
}

/// 存着的消息 → 条目。工具结果、思考块不显示。
pub fn from_messages(messages: &[Message]) -> Vec<Entry> {
    let mut out = Vec::new();
    for m in messages {
        for (index, b) in m.blocks.iter().enumerate() {
            match (m.role, b) {
                // 整理第二步的材料是程序生成的：只显示第一行。
                (Role::User, Block::Text { text }) if text.starts_with(kb_ai::AGENDA_HEAD) => out.push(Entry::Faint(kb_ai::AGENDA_HEAD.into())),
                (Role::User, Block::Text { text }) => out.push(Entry::User(text.clone())),
                (Role::Assistant, Block::Text { text }) => out.push(Entry::Ai(text.clone())),
                (Role::Assistant, Block::ToolUse { name, input, .. }) => out.push(Entry::Faint(tool_line(name, input))),
                (_, Block::CanvasRef { canvas_id, rev }) => out.push(Entry::Canvas { region: *canvas_id, rev: *rev }),
                (_, Block::ComponentRef { component_id, rev, kind }) => out.push(Entry::Component { component: *component_id, rev: *rev, kind: kind.clone() }),
                (_, Block::Proposal { tool, input, label, accepted, declined }) => {
                    let members = if tool == "propose_topic" { kb_ai::topic_members(&serde_json::from_str(input).unwrap_or_default()).into_iter().collect() } else { Vec::new() };
                    out.push(Entry::Proposal { message: m.id, index, label: label.clone(), accepted: *accepted, declined: *declined, members });
                }
                _ => {}
            }
        }
    }
    out
}

/// 把一个流式事件并进条目。返回这一轮改白板的操作（要记进撤销历史），和结束状态（一轮结束时）。
pub fn apply(entries: &mut Vec<Entry>, ev: SessionEvent) -> (Option<Vec<String>>, Option<Status>) {
    match ev {
        SessionEvent::Text(t) => match entries.last_mut() {
            Some(Entry::Ai(s)) => s.push_str(&t),
            _ => entries.push(Entry::Ai(t)),
        },
        SessionEvent::ToolCall { name, input, .. } => entries.push(Entry::Faint(tool_line(&name, &input))),
        SessionEvent::ToolResult { .. } => {}
        SessionEvent::Canvas { canvas_id, rev } => entries.push(Entry::Canvas { region: canvas_id, rev }),
        SessionEvent::Component { component_id, rev, kind } => entries.push(Entry::Component { component: component_id, rev, kind }),
        SessionEvent::Action(ops) => return (Some(ops), None),
        SessionEvent::Done(status) => {
            if status != Status::Finished {
                entries.push(Entry::Faint(status.to_string()));
            }
            return (None, Some(status));
        }
    }
    (None, None)
}

/// 工具调用的一行：命令名，加上参数里最能认出是哪张卡的那个值（标题、节点、查询词、白板）。
fn tool_line(name: &str, input: &str) -> String {
    let args: Value = serde_json::from_str(input).unwrap_or(Value::Null);
    let brief = ["title", "node", "query", "canvas_id", "from"].iter().find_map(|k| args[k].as_str());
    match brief {
        Some(b) => format!("{name} · {b}"),
        None => name.to_string(),
    }
}
