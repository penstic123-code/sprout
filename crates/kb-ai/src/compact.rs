//! 长对话自动压缩（design/tokens.md 第 2 节），取代滑动窗口。
//! 为什么：滑动窗口每轮往后挪，请求的前缀每轮都变——提示缓存不命中，之前的思考块也全部失效。
//! 压缩后请求 = 摘要 + 压缩点之后的消息，两次压缩之间只往后追加，前缀只在压缩那一轮变一次。
//!
//! 只在用户发话、新一轮开始前压（会话循环 `Chat::open` 调），工具循环中途不压，一轮里的思考链保持完整。
//! 摘要由例行活模型另发一次请求来写（不带工具表），存成一条追加的消息 `Block::Compact { upto, text }`，旧消息不删。
//! 留下的最近几轮原文要删掉思考块：官方规定，摘要是自己代码写的，留下那几轮的思考块过不了前缀检查，
//! 要删掉 thinking 和 redacted_thinking（其余块照留）；摘要之后新产生的思考块有效
//! （依据：https://platform.claude.com/docs/en/build-with-claude/compaction-thinking-blocks 「When your code writes the summary」，2026-11-25）。
//! 不用官方服务器端压缩（`compact-2026-09-04`）：它要由当前的贵模型写摘要；会话本来就在自己的 SQLite 里，自己存一块最直接。

use std::sync::atomic::AtomicBool;

use kb_domain::{Block, Message, Role, Tokens};

use crate::provider::{ModelError, ModelEvent, ModelProvider, TurnRequest};

const PROMPT: &str = include_str!("../../../assets/prompts/compact.md");
/// 存下的摘要的第一行：告诉聊天模型这段是什么。它是存进会话的字节，改了不影响旧会话（旧摘要原样重发）。
const HEAD: &str = "（之前的对话已折叠，以下是摘要）";

/// 用户发话（不是装工具结果的那种用户消息）：一轮从这样一条开始。
fn is_prompt(m: &Message) -> bool {
    m.role == Role::User && !m.blocks.iter().any(|b| matches!(b, Block::ToolResult { .. }))
}

/// 一条消息里的压缩摘要（upto, 文字）；装摘要的消息只放这一块。
pub(crate) fn summary(m: &Message) -> Option<(u64, &str)> {
    m.blocks.iter().find_map(|b| if let Block::Compact { upto, text } = b { Some((*upto, text.as_str())) } else { None })
}

/// 折到哪里：`msgs` 是现在请求里带的原文（不含摘要消息），最近 `keep_turns` 轮留下，返回要折叠的条数。
/// 留下的部分一定从用户发话开始，所以请求里摘要后面接的还是一条用户消息。轮数不够就不折（None）。
pub(crate) fn fold_count(msgs: &[Message], keep_turns: usize) -> Option<usize> {
    let prompts: Vec<usize> = msgs.iter().enumerate().filter(|(_, m)| is_prompt(m)).map(|(i, _)| i).collect();
    let cut = if keep_turns == 0 { msgs.len() } else { *prompts.len().checked_sub(keep_turns).and_then(|i| prompts.get(i))? };
    (cut > 0).then_some(cut)
}

fn clip(s: &str, n: usize) -> String {
    match s.char_indices().nth(n) {
        Some((at, _)) => format!("{}…", &s[..at]),
        None => s.to_string(),
    }
}

/// 交给摘要模型的材料：上一次的摘要 + 要折叠的消息写成纯文字。
/// 思考块、白板概要（压缩后下一轮会重发完整概要）、嵌入卡、待确认不写；工具调用写成"工具名 + 截短的参数"，结果截短。
fn material(prev: Option<&str>, folded: &[Message], clip_chars: usize) -> String {
    let mut out = String::new();
    if let Some(p) = prev {
        out.push_str("【上一次的摘要】\n");
        out.push_str(p);
        out.push_str("\n\n");
    }
    out.push_str("【要折叠的对话】\n");
    for m in folded {
        for b in &m.blocks {
            let line = match (m.role, b) {
                (Role::User, Block::Text { text }) => format!("用户：{text}"),
                (Role::Assistant, Block::Text { text }) => format!("AI：{text}"),
                (_, Block::ToolUse { name, input, .. }) => format!("调用 {name} {}", clip(input, clip_chars)),
                (_, Block::ToolResult { output, is_error, .. }) => format!("{}：{}", if *is_error { "出错" } else { "结果" }, clip(output, clip_chars)),
                _ => continue,
            };
            out.push_str(&line);
            out.push('\n');
        }
    }
    out
}

/// 请例行活模型写摘要。返回要存的块（第一行是 HEAD）和这次请求的用量（记进用量表，task = routine）。
/// 模型什么文字也没给就是 None：这一轮不压，下一轮再试。
pub(crate) fn summarize(
    provider: &dyn ModelProvider,
    prev: Option<&str>,
    folded: &[Message],
    clip_chars: usize,
    cancel: &AtomicBool,
) -> Result<(Option<Block>, Option<Tokens>), ModelError> {
    let upto = folded.last().expect("fold_count 保证至少折一条").seq;
    let req = TurnRequest { system: PROMPT.into(), tools: Vec::new(), history: vec![(Role::User, vec![Block::Text { text: material(prev, folded, clip_chars) }])] };
    let (mut text, mut used) = (String::new(), None);
    provider.stream(&req, cancel, &mut |ev| match ev {
        ModelEvent::Text(t) => text.push_str(&t),
        ModelEvent::Usage(t) => used = Some(t),
        // 摘要请求不带工具；思考块只属于这次请求，不存。
        ModelEvent::Block(_) => {}
    })?;
    let text = text.trim();
    Ok(((!text.is_empty()).then(|| Block::Compact { upto, text: format!("{HEAD}\n{text}") }), used))
}
