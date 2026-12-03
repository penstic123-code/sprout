//! 每日整理（chat-ai.md、design/organize.md）：没有界面的会话，同一个 provider、同一套工具，换一份系统提示。
//! 开头先写概念（organize_concepts.rs，隐藏联系）。然后两步，顺序照 organize.md：
//! 1. 连接：草稿转正、提议关系（`suggest`）、放进区域（这轮开始时有草稿才做）；
//! 2. 去重、过时、主题：代码挑出候选（organize_agenda.rs），AI 判断后调 merge / supersede / propose_topic。
//! 低风险的（草稿转正、建议、放置）立即执行；`[organize] confirm` 里的大改动只记成"待确认"，
//! 整轮最后作为一条消息（`Block::Proposal`）写进"整理"会话，用户点确认才由 `accept` 执行。
//! 整轮立即执行的操作 id 放在报告里，也随一块 `Block::Organized`（结果小卡）写进同一条消息，界面一钮整体撤销（`Request::Revert`）。摘要是这轮 AI 说的话。

use std::{path::Path, sync::{atomic::AtomicBool, Arc}};

use kb_command::{compact, Ctx, Engine, TOPIC_KIND};
use kb_domain::{Actor, Block, Change, Id, RelationStatus, Role, Status as NodeStatus};
use serde_json::json;

use crate::{
    local::{Local, LocalCli},
    event::{SessionEvent, Status},
    organize_agenda::{self, Pending},
    organize_concepts, organize_due, organize_hidden,
    organize_progress::{Act, Progress, Step as Phase, Touched},
    provider::ModelProvider,
    session::Chat,
    settings::{AiSettings, Settings, Task},
};

const PROMPT: &str = include_str!("../../../assets/prompts/organize.md");
/// 固定的会话标题：每次整理都写进同一个会话。
pub const SESSION_TITLE: &str = kb_domain::ORGANIZE_SESSION;
/// 第 ① 步开场白的第一行；下面接今天要处理的卡（上次整理之后新建或改过的草稿）。
pub const KICKOFF: &str = "开始今天的整理。";
const NOTHING: &str = "没有要整理的。";

#[derive(Debug)]
pub struct OrganizeReport {
    pub status: Status,
    /// 整轮立即执行的操作 id，从旧到新；撤销时倒着撤。
    pub ops: Vec<String>,
    pub confirmed: usize,
    pub suggested: usize,
    /// 转正的、新提议了关系的卡（界面的结果行点了跳过去）。
    pub touched: Touched,
    /// 记成"待确认"的条数。
    pub held: usize,
    pub summary: String,
}

/// 找"整理"会话，没有就建。
fn session(engine: &Engine) -> Result<Id, String> {
    let found = engine.store().sessions().map_err(|e| e.to_string())?.into_iter().find(|s| s.title == SESSION_TITLE);
    if let Some(s) = found {
        return Ok(s.id);
    }
    crate::session::new_session(engine, SESSION_TITLE)
}

/// 从操作记录数：草稿转正几张、新提议几条关系（和各自动过的卡），和这轮动过的卡（节点 id，先后顺序、不重复）。
fn count(engine: &Engine, ops: &[String]) -> (usize, usize, Touched, Vec<Id>) {
    let (mut confirmed, mut suggested, mut touched, mut cards) = (0, 0, Touched::default(), Vec::new());
    for rec in ops.iter().filter_map(|id| engine.store().op(id).ok().flatten()) {
        for ch in &rec.op.changes {
            let Change::Note { before, after: Some(a) } = ch else { continue };
            if !cards.contains(&a.node.id) {
                cards.push(a.node.id);
            }
            let Some(b) = before else { continue };
            let was_draft = b.node.status == NodeStatus::Draft && a.node.status == NodeStatus::Confirmed;
            let was = |r: &kb_domain::Relation| b.relations.iter().any(|o| o.same_edge(r.from, r.to, &r.kind) && o.status == RelationStatus::Suggested);
            let new = a.relations.iter().filter(|r| r.status == RelationStatus::Suggested && !was(r)).count();
            confirmed += was_draft as usize;
            suggested += new;
            if was_draft {
                touched.confirmed.push(a.node.id);
            }
            if new > 0 {
                touched.linked.push(a.node.id);
            }
        }
    }
    (confirmed, suggested, touched, cards)
}

/// 跑一次整理，阻塞到模型说完。第 ① 步用 `routine` 模型、第 ② 步用 `hard` 模型（design/tokens.md 第 5 节）。
/// 两步都没有材料就不请模型，也不往会话里写（只返回报告里的一句）。
/// 出发集合只有一个：上次整理（`vault` 里记的快照版本号）之后新建或改过的草稿；没处理完留作草稿的，第二天不再送。整理完整跑完才推进版本号。
/// `cancel` 置位（关窗口）就在当前这一步停下，不再开下一步；已写的改动都在操作日志里，照常返回。
pub fn organize(engine: Arc<Engine>, routine: Arc<dyn ModelProvider>, hard: Arc<dyn ModelProvider>, settings: &Settings, vault: &Path, cancel: &AtomicBool) -> Result<OrganizeReport, String> {
    organize_with(engine, Models::Api { routine, hard }, settings, vault, cancel, &mut |_| {})
}

/// 谁来答整理：密钥走的接口（两步各一个模型），或一种本机 CLI（模型按设置里 routine / hard 两种任务；Codex 共用一个）。
/// 几条路里带工具的步骤都是同一套会话循环、同一份提示和限制（工具排除、上限、待确认），只是工具循环由谁跑不同（chat-ai.md「本机 CLI」）。
pub enum Models {
    Api { routine: Arc<dyn ModelProvider>, hard: Arc<dyn ModelProvider> },
    Local(Local),
}

/// `progress`：做到哪一步、做了哪一类事时调（organize_progress.rs），在整理线程上，界面据此显示进度。
pub fn organize_with(engine: Arc<Engine>, models: Models, settings: &Settings, vault: &Path, cancel: &AtomicBool, progress: &mut dyn FnMut(Progress)) -> Result<OrganizeReport, String> {
    // 带工具的步骤用的会话；不带工具的问答（写概念、隐藏联系）用 routine 那个 provider。
    let (routine, chat_for): (Arc<dyn ModelProvider>, Box<dyn Fn(Task, &AiSettings) -> Result<Chat, String>>) = match models {
        Models::Api { routine, hard } => {
            let (r, e) = (routine.clone(), engine.clone());
            (routine, Box::new(move |task, ai| Chat::with(e.clone(), if task == Task::Hard { hard.clone() } else { r.clone() }, ai.clone(), PROMPT, task)))
        }
        Models::Local(kind) => {
            let (e, v, st) = (engine.clone(), vault.to_path_buf(), settings.clone());
            (Arc::new(LocalCli::text(kind, vault, settings, Task::Routine)?), Box::new(move |task, ai| Chat::local_with(kind, e.clone(), &v, &st, ai.clone(), PROMPT, task)))
        }
    };
    let s = &settings.organize;
    let mut ai = settings.ai.clone();
    ai.max_tool_calls = s.max_tool_calls;
    ai.tools_exclude = s.tools_exclude.clone();
    ai.hold = s.confirm.clone();
    // 整理自己会 suggest，不再叠一层当场建议。
    ai.instant_suggest = 0;
    // 出发集合先取：下面 settle 和整理自己的改动不算"用户改的"。排序让每次分批一样。
    let since = organize_due::last_rev(vault).unwrap_or(0);
    let snap = engine.store().snapshot();
    let mut fresh: Vec<&kb_domain::Node> = snap.nodes.values().filter(|n| n.status == NodeStatus::Draft && n.kind != TOPIC_KIND && snap.updated.get(&n.id).copied().unwrap_or(0) > since).collect();
    fresh.sort_by_key(|n| n.id);
    let kickoff = compact(&json!({ "cards": fresh.iter().map(|n| json!({ "id": n.id, "title": n.gist() })).collect::<Vec<_>>() }), engine.store())?;
    let fresh: Vec<Id> = fresh.iter().map(|n| n.id).collect();
    drop(snap);
    progress(Progress::Step(Phase::Connect));
    // 第 ① 步：先把包含关系和空间父级收拾一致（没有要动的就不写）。
    engine.exec("settle", json!({}), &Ctx::new(Actor::Ai)).map_err(|e| e.to_string())?;
    let session = session(&engine)?;
    // 隐藏联系：先给新卡和改过的卡写概念，再找卡对、判断、写建议（organize.md「每日整理里的位置」）。
    // 附加功能，出错只记一笔，不挡后面的整理。
    let written = organize_concepts::write(&engine, &*routine, s, session, &fresh, cancel);
    let mut ops = organize_hidden::propose(&engine, &*routine, &s.hidden, session, &written, cancel).unwrap_or_else(|e| {
        eprintln!("隐藏联系没做成：{e}");
        Vec::new()
    });
    let history = engine.store().messages(session).map_err(|e| e.to_string())?;
    let start = history.last().map_or(0, |m| m.seq);
    // 请求只带这次整理的消息：前几天的整理记录对今天没用（design/tokens.md 第 2 节"整理会话"）。
    let connect = chat_for(Task::Routine, &ai)?.since(start);
    let pending = Pending::from_blocks(history.iter().flat_map(|m| &m.blocks));

    let step = |chat: &Chat, text: &str, ops: &mut Vec<String>, progress: &mut dyn FnMut(Progress)| {
        chat.run(session, None, text, cancel, &mut |e| match e {
            SessionEvent::Action(done) => ops.extend(done),
            SessionEvent::ToolCall { name, input, .. } => Act::of_call(&name, &input).into_iter().for_each(|a| progress(Progress::Did(a))),
            _ => {}
        })
    };
    let (mut status, mut asked) = (Status::Finished, false);
    let mut judge = None;
    if !fresh.is_empty() {
        (status, asked) = (step(&connect, &format!("{KICKOFF}
{kickoff}"), &mut ops, &mut *progress), true);
    }
    if status == Status::Finished
        && let Some(text) = organize_agenda::build(&engine, &fresh, &pending, s, &settings.pivot)
    {
        progress(Progress::Step(Phase::Tidy));
        // ② 步只看自己的开场白（材料全在里面）：不带 ① 步的消息，那里有 routine 模型签名的 Thinking，换模型重放会被拒（session.rs 头注释）。
        let seen = engine.store().messages(session).map_err(|e| e.to_string())?.last().map_or(start, |m| m.seq);
        judge = Some(chat_for(Task::Hard, &ai)?.since(seen));
        (status, asked) = (step(judge.as_ref().unwrap(), &text, &mut ops, &mut *progress), true);
    }
    // 版本号取整理结束时的：整理自己改的卡不会在明天又算成"新"；没跑完（取消、出错提前返回）不推进，下次接着做。
    if status == Status::Finished {
        organize_due::mark_rev(vault, engine.store().snapshot().rev)?;
    }
    if !asked {
        return Ok(OrganizeReport { status, ops, confirmed: 0, suggested: 0, touched: Touched::default(), held: 0, summary: NOTHING.into() });
    }
    let mut held = connect.take_held();
    held.extend(judge.iter().flat_map(|j| j.take_held()));
    let (confirmed, suggested, touched, cards) = count(&engine, &ops);
    // 待确认和结果小卡一起作为这轮最后一条消息；小卡带着整轮的操作 id，界面一钮整体撤销。
    let mut tail = held.clone();
    if !ops.is_empty() {
        tail.push(Block::Organized { ops: ops.clone(), added: confirmed as u32, linked: suggested as u32, cards });
    }
    if !tail.is_empty() {
        connect.append(session, &[(Role::Assistant, &tail[..])], Actor::Ai)?;
    }
    let messages = engine.store().messages(session).map_err(|e| e.to_string())?;
    let said = messages.iter().filter(|m| m.seq > start && m.role == Role::Assistant).flat_map(|m| &m.blocks);
    let summary = said.filter_map(|b| if let Block::Text { text } = b { Some(text.as_str()) } else { None }).collect::<Vec<_>>().join("\n");
    Ok(OrganizeReport { status, ops, confirmed, suggested, touched, held: held.len(), summary })
}
