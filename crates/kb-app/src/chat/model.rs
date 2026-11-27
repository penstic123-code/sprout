//! 聊天栏显示什么：存着的消息和流式事件都变成同一种条目（用户的话、AI 的文字、工具调用、嵌入的白板、状态一行、日期分隔）。
//! 只是规则，不画；画在 view.rs。

use kb_ai::{SessionEvent, Status};
use kb_domain::{Block, Id, Message, Role, Snapshot};
use serde_json::Value;

#[derive(Clone, Debug, PartialEq)]
pub enum Entry {
    User(String),
    Ai(String),
    /// 结束状态：一行淡字。
    Faint(String),
    /// 工具调用：命令名 + 参数里最能认出是哪张卡的那个值（原样存，id 在画的时候按最新快照换成标题：事件到的时候快照还没有刚建的卡）。
    Tool { name: String, brief: Option<String> },
    Canvas { region: Id, rev: u64 },
    /// 一轮里的演示（design/ai-demo.md）：演示板（枢纽卡）+ 按先后的步骤（标题、讲到的卡）。同一轮同一块板的 DemoStep 并进第一条（`demo`）。
    Demo { board: Id, steps: Vec<(String, Vec<Id>)> },
    /// 组件卡（ComponentRef，进度、关系白板……）：组件 id + 当时的版本 + kind（排版要先知道高度）。
    Component { component: Id, rev: u64, kind: String },
    /// 整理留下的待确认（消息 id、第几块）：一句话 + 确认按钮。点过没有以库为准（`Reply::Proposals`），这里不记。
    Proposal { message: Id, index: usize, label: String },
    /// 日期分隔（"今天 · 11月26日"）：换了一天的第一句话之前插一条。消息没有存时间，所以只有这一次打开期间发的话才有（`day_mark`）。
    Day(String),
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
                (Role::Assistant, Block::ToolUse { name, input, .. }) => out.push(tool(name, input)),
                (_, Block::CanvasRef { canvas_id, rev }) => out.push(Entry::Canvas { region: *canvas_id, rev: *rev }),
                (_, Block::DemoStep { board, title, cards }) => demo(&mut out, *board, title, cards),
                (_, Block::ComponentRef { component_id, rev, kind }) => out.push(Entry::Component { component: *component_id, rev: *rev, kind: kind.clone() }),
                (_, Block::Proposal { label, .. }) => out.push(Entry::Proposal { message: m.id, index, label: label.clone() }),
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
        SessionEvent::ToolCall { name, input, .. } => entries.push(tool(&name, &input)),
        SessionEvent::ToolResult { .. } => {}
        SessionEvent::Canvas { canvas_id, rev } => entries.push(Entry::Canvas { region: canvas_id, rev }),
        SessionEvent::Component { component_id, rev, kind } => entries.push(Entry::Component { component: component_id, rev, kind }),
        SessionEvent::DemoStep { board, title, cards } => demo(entries, board, &title, &cards),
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

/// 一个步骤块并进条目：这一轮（最后一句用户的话之后）已有同一块板的演示条就接在它后面，否则新起一条。
fn demo(entries: &mut Vec<Entry>, board: Id, title: &str, cards: &[Id]) {
    let turn = entries.iter().rposition(|e| matches!(e, Entry::User(_))).map_or(0, |i| i + 1);
    let step = (title.to_string(), cards.to_vec());
    match entries[turn..].iter_mut().find_map(|e| if let Entry::Demo { board: b, steps } = e { (*b == board).then_some(steps) } else { None }) {
        Some(steps) => steps.push(step),
        None => entries.push(Entry::Demo { board, steps: vec![step] }),
    }
}

/// 工具调用 → 条目：参数里最能认出是哪张卡的那个值（标题、节点、查询词、白板）。
fn tool(name: &str, input: &str) -> Entry {
    let args: Value = serde_json::from_str(input).unwrap_or(Value::Null);
    let brief = ["title", "node", "query", "canvas_id", "from"].iter().find_map(|k| args[k].as_str()).map(String::from);
    Entry::Tool { name: name.into(), brief }
}

/// AI 建的卡在快照里的样子：（卡名，所在区域）。值是卡片 id 取它的标题；是标题就原样显示，再按标题找刚建的那张卡（事件到的时候快照可能还没有它）。
pub fn card_ref(brief: Option<&str>, snap: &Snapshot) -> (String, Option<Id>) {
    let b = brief.unwrap_or_default();
    let node = b.parse::<Id>().ok().and_then(|id| snap.nodes.get(&id)).or_else(|| snap.nodes.values().find(|n| n.title == b));
    let title = node.map_or_else(|| b.to_string(), |n| n.title.clone());
    let region = node.and_then(|n| snap.instances.iter().find(|i| i.node == n.id)).map(|i| i.region);
    (title, region)
}

/// 今天的日期分隔文字。
pub fn day_mark() -> String {
    use chrono::Datelike;
    let t = chrono::Local::now();
    format!("今天 · {}月{}日", t.month(), t.day())
}

/// 选中的几轮（每轮开头的下标）→ keep 命令的 turns：问 = 那句用户的话，答 = 到下一句用户的话之前所有 AI 文字，空行隔开。
pub fn turns(entries: &[Entry], starts: &[usize]) -> Vec<Value> {
    starts
        .iter()
        .filter_map(|&i| {
            let Some(Entry::User(ask)) = entries.get(i) else { return None };
            let answer: Vec<&str> = entries[i + 1..].iter().take_while(|e| !matches!(e, Entry::User(_))).filter_map(|e| if let Entry::Ai(t) = e { Some(t.as_str()) } else { None }).collect();
            Some(serde_json::json!({ "ask": ask, "answer": answer.join("\n\n") }))
        })
        .collect()
}
