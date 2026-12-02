//! 整理留在"整理"会话里、还没点的提议（确认、拒绝都没做过）：白板的虚线框和聊天栏的按钮读的就是这一份。
//! 状态以库为准：界面在确认 / 拒绝 / 撤销 / 重做之后重读，不自己记标记。

use kb_command::Engine;
use kb_domain::{Block, Id};

use crate::{organize::SESSION_TITLE, organize_agenda::topic_circle};

pub struct Waiting {
    pub message: Id,
    /// 在这条消息的第几块。
    pub index: usize,
    /// 白板要圈的卡（只有 propose_topic 有，见 `topic_circle`）。
    pub circle: Vec<Id>,
    /// 给人看的一句话（提议块的 label）。
    /// 提议是哪种工具（merge / supersede / propose_topic）：主页那一行按它换图标。
    pub tool: String,
    pub label: String,
}

pub fn waiting(engine: &Engine) -> Vec<Waiting> {
    let store = engine.store();
    let Some(session) = store.sessions().ok().and_then(|v| v.into_iter().find(|s| s.title == SESSION_TITLE)) else { return Vec::new() };
    let snap = store.snapshot();
    let messages = store.messages(session.id).inspect_err(|e| eprintln!("读不了消息：{e}")).unwrap_or_default();
    let mut out = Vec::new();
    for m in &messages {
        for (index, b) in m.blocks.iter().enumerate() {
            if let Block::Proposal { tool, input, label, accepted: false, declined: false } = b {
                let circle = if tool == "propose_topic" { topic_circle(&serde_json::from_str(input).unwrap_or_default(), &snap) } else { Vec::new() };
                out.push(Waiting { message: m.id, index, circle, label: label.clone(), tool: tool.clone() });
            }
        }
    }
    out
}
