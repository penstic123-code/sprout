//! 每日整理（chat-ai.md、organize.md 的最基础一层）：没有界面的会话，同一个 provider、同一套工具，换一份系统提示。
//! 只做三件事：草稿转正、提议关系（`suggest`）、放进区域；合并、过时标记、主题涌现是 P7b，不在这里。
//! 整轮的改动操作 id 放在报告里，界面按顺序倒着撤销就是"一键撤销"（和聊天一轮的 `SessionEvent::Action` 同一个办法）。
//! 摘要就是模型最后说的那条消息，留在固定的"整理"会话里，界面以后读它。

use std::sync::{atomic::AtomicBool, Arc};

use kb_command::{Ctx, Engine};
use kb_domain::{Actor, Block, Change, Id, RelationStatus, Role, Status as NodeStatus};
use serde_json::json;

use crate::{
    event::{SessionEvent, Status},
    provider::ModelProvider,
    session::Chat,
    settings::Settings,
};

const PROMPT: &str = include_str!("../../../assets/prompts/organize.md");
/// 固定的会话标题：每次整理都写进同一个会话。
pub const SESSION_TITLE: &str = "整理";
const KICKOFF: &str = "开始今天的整理。";
const NOTHING: &str = "没有要整理的草稿。";

#[derive(Debug)]
pub struct OrganizeReport {
    pub status: Status,
    /// 整轮改动的操作 id，从旧到新；撤销时倒着撤。
    pub ops: Vec<String>,
    pub confirmed: usize,
    pub suggested: usize,
    pub summary: String,
}

/// 找"整理"会话，没有就建。
fn session(engine: &Engine) -> Result<Id, String> {
    let found = engine.store().sessions().map_err(|e| e.to_string())?.into_iter().find(|s| s.title == SESSION_TITLE);
    if let Some(s) = found {
        return Ok(s.id);
    }
    let out = engine.exec("chat_session", json!({ "title": SESSION_TITLE }), &Ctx::new(Actor::User)).map_err(|e| e.to_string())?;
    out["id"].as_str().and_then(|s| s.parse().ok()).ok_or_else(|| "新会话没有 id".to_string())
}

/// 从操作记录数：草稿转正几张、新提议几条关系。
fn count(engine: &Engine, ops: &[String]) -> (usize, usize) {
    let (mut confirmed, mut suggested) = (0, 0);
    for rec in ops.iter().filter_map(|id| engine.store().op(id).ok().flatten()) {
        for ch in &rec.op.changes {
            let Change::Note { before: Some(b), after: Some(a) } = ch else { continue };
            confirmed += (b.node.status == NodeStatus::Draft && a.node.status == NodeStatus::Confirmed) as usize;
            let was = |r: &kb_domain::Relation| b.relations.iter().any(|o| o.same_edge(r.from, r.to, &r.kind) && o.status == RelationStatus::Suggested);
            suggested += a.relations.iter().filter(|r| r.status == RelationStatus::Suggested && !was(r)).count();
        }
    }
    (confirmed, suggested)
}

/// 跑一次整理，阻塞到模型说完。没有草稿就不请模型（省一次调用），只在会话里记一句。
pub fn organize(engine: Arc<Engine>, provider: Arc<dyn ModelProvider>, settings: &Settings) -> Result<OrganizeReport, String> {
    let mut ai = settings.ai.clone();
    ai.max_tool_calls = settings.organize.max_tool_calls;
    ai.tools_exclude = settings.organize.tools_exclude.clone();
    let chat = Chat::with(engine.clone(), provider, ai, PROMPT)?;
    let session = session(&engine)?;

    if !engine.store().snapshot().nodes.values().any(|n| n.status == NodeStatus::Draft) {
        chat.append(session, Role::Assistant, &[Block::Text { text: NOTHING.into() }], Actor::Ai)?;
        return Ok(OrganizeReport { status: Status::Finished, ops: vec![], confirmed: 0, suggested: 0, summary: NOTHING.into() });
    }

    let mut ops = Vec::new();
    let status = chat.run(session, None, KICKOFF, &AtomicBool::new(false), &mut |e| {
        if let SessionEvent::Action(done) = e {
            ops = done;
        }
    });
    let messages = engine.store().messages(session).map_err(|e| e.to_string())?;
    let summary = match messages.last() {
        Some(m) if m.role == Role::Assistant => m.blocks.iter().filter_map(|b| if let Block::Text { text } = b { Some(text.as_str()) } else { None }).collect(),
        _ => String::new(),
    };
    let (confirmed, suggested) = count(&engine, &ops);
    Ok(OrganizeReport { status, ops, confirmed, suggested, summary })
}
