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
    /// AI 出的待收闪卡。按工具调用和结果配对，标题改过或相同也不会收错。
    Suggest(Vec<Suggestion>),
    Canvas { region: Id, rev: u64 },
    /// 一轮里的演示（design/ai-demo.md）：那块板（步骤块的 board）+ 按先后的步骤 + AI 报的一共几步。同一轮同一块板的 DemoStep 并进第一条（`demo`）。
    Demo { board: Id, steps: Vec<DemoStep>, total: Option<u32> },
    /// 组件卡（ComponentRef，进度、关系白板……）：组件 id + 当时的版本 + kind（排版要先知道高度）。
    Component { component: Id, rev: u64, kind: String },
    /// 整理留下的待确认（消息 id、第几块）：一句话 + 确认按钮。点过没有以库为准（`Reply::Proposals`），这里不记。
    Proposal { message: Id, index: usize, label: String },
    /// 每日整理的结果小卡（`Block::Organized`）：所在消息 id（展开、撤销过的记号按它记）、整轮操作 id、新增几张、关联几条、动过的卡。
    Result { message: Id, ops: Vec<String>, added: u32, linked: u32, cards: Vec<Id> },
    /// 日期分隔（"今天 · 11月26日"）：换了一天的第一句话之前插一条。消息没有存时间，所以只有这一次打开期间发的话才有（`day_mark`）。
    Day(String),
    /// 上一句用户的话附着的选中（实例 / 区域 id，画成小片一排）：存下来的 `Block::Picks` 和当场发出的都变成它。
    Picks(Vec<Id>),
}

#[derive(Clone, Debug, PartialEq)]
pub enum Suggestion {
    Waiting(String),
    Short(u32),
    Card(Id),
    Unavailable,
}

impl Suggestion {
    fn result(output: &str) -> Self {
        // 命令的模型文本用短编号；也读本地工具返回的原始 JSON。
        let raw = serde_json::from_str::<Value>(output).ok();
        let id = raw.as_ref().and_then(|v| v["id"].as_str())
            .or_else(|| output.lines().find_map(|s| s.trim().strip_prefix("id:")).map(str::trim));
        match id {
            Some(s) if s.starts_with('#') => s[1..].parse().map(Self::Short).unwrap_or(Self::Unavailable),
            Some(s) => s.parse().map(Self::Card).unwrap_or(Self::Unavailable),
            None => Self::Unavailable,
        }
    }
}

/// 连续多次调用时，结果可以乱序回来。失败或无法识别的结果绝不按标题猜。
fn tool_result(entries: &mut [Entry], call: &str, output: &str, failed: bool) {
    for entry in entries.iter_mut().rev() {
        if let Entry::Suggest(items) = entry
            && let Some(item) = items.iter_mut().rev().find(|s| matches!(s, Suggestion::Waiting(id) if id == call))
        {
            *item = if failed { Suggestion::Unavailable } else { Suggestion::result(output) };
            return;
        }
    }
}

/// 演示的一步：标题、讲到的卡（节点 id）。
#[derive(Clone, Debug, PartialEq)]
pub struct DemoStep {
    pub title: String,
    pub cards: Vec<Id>,
}

/// 存着的消息 → 条目。工具结果、思考块不显示。
pub fn from_messages(messages: &[Message]) -> Vec<Entry> {
    let mut out = Vec::new();
    for m in messages {
        for (index, b) in m.blocks.iter().enumerate() {
            match (m.role, b) {
                // 整理两步的开场是程序生成的提示和卡片表，给 AI 看的：不显示，用户只看 AI 的结果。
                (Role::User, Block::Text { text }) if text.starts_with(kb_ai::AGENDA_HEAD) || text.starts_with(kb_ai::ORGANIZE_KICKOFF) => {}
                (Role::User, Block::Text { text }) => out.push(Entry::User(text.clone())),
                (Role::User, Block::Picks { ids, .. }) if !ids.is_empty() => out.push(Entry::Picks(ids.clone())),
                (Role::Assistant, Block::Text { text }) => out.push(Entry::Ai(text.clone())),
                (Role::Assistant, Block::ToolUse { id, name, input }) => push_tool(&mut out, id, name, input),
                (_, Block::ToolResult { id, output, is_error }) => tool_result(&mut out, id, output, *is_error),
                (_, Block::CanvasRef { canvas_id, rev }) => out.push(Entry::Canvas { region: *canvas_id, rev: *rev }),
                (_, Block::DemoStep { board, title, cards, total }) => demo(&mut out, *board, title, cards, *total),
                (_, Block::ComponentRef { component_id, rev, kind }) => out.push(Entry::Component { component: *component_id, rev: *rev, kind: kind.clone() }),
                (_, Block::Proposal { label, .. }) => out.push(Entry::Proposal { message: m.id, index, label: label.clone() }),
                (_, Block::Organized { ops, added, linked, cards }) => out.push(Entry::Result { message: m.id, ops: ops.clone(), added: *added, linked: *linked, cards: cards.clone() }),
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
        SessionEvent::ToolCall { id, name, input } => push_tool(entries, &id, &name, &input),
        SessionEvent::ToolResult { id, output, is_error } => tool_result(entries, &id, &output, is_error),
        SessionEvent::Canvas { canvas_id, rev } => entries.push(Entry::Canvas { region: canvas_id, rev }),
        SessionEvent::Component { component_id, rev, kind } => entries.push(Entry::Component { component: component_id, rev, kind }),
        SessionEvent::DemoStep { board, title, cards, total } => demo(entries, board, &title, &cards, total),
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
/// 一共几步取报过的最大的（AI 只在第一步写，后面没写的不抹掉）。
fn demo(entries: &mut Vec<Entry>, board: Id, title: &str, cards: &[Id], of: Option<u32>) {
    let turn = entries.iter().rposition(|e| matches!(e, Entry::User(_))).map_or(0, |i| i + 1);
    let step = DemoStep { title: title.to_string(), cards: cards.to_vec() };
    match entries[turn..].iter_mut().find_map(|e| if let Entry::Demo { board: b, steps, total } = e { (*b == board).then_some((steps, total)) } else { None }) {
        Some((steps, total)) => {
            steps.push(step);
            *total = (*total).max(of);
        }
        None => entries.push(Entry::Demo { board, steps: vec![step], total: of }),
    }
}

/// 演示条的每一片讲到哪了：报了一共几步就补上没讲到的（空心）；这一轮还在讲（running 且是最后一条演示）时最后一片是正在讲的（墨色）。
pub fn step_marks(done: usize, total: Option<u32>, running: bool) -> Vec<kb_ui::StepMark> {
    let all = done.max(total.unwrap_or(0) as usize);
    (0..all)
        .map(|k| match k {
            k if k >= done => kb_ui::StepMark::Ahead,
            k if running && k + 1 == done => kb_ui::StepMark::Now,
            _ => kb_ui::StepMark::Done,
        })
        .collect()
}

/// 工具调用并进条目：`propose_card` 是待收卡（同一轮里连着的、中间只隔着收起的工具日志的并成一条），`compose` 按新建的卡拆成逐条记录，别的是 `tool`。
fn push_tool(entries: &mut Vec<Entry>, call: &str, name: &str, input: &str) {
    if name == "compose" {
        let args: Value = serde_json::from_str(input).unwrap_or(Value::Null);
        let new_cards: Vec<String> = args["cards"]
            .as_array()
            .into_iter()
            .flatten()
            .filter(|c| c["node"].as_str().is_none_or(|s| s.trim().is_empty()))
            .map(|c| c["title"].as_str().unwrap_or("").trim().to_string())
            .collect();
        if new_cards.is_empty() {
            entries.push(Entry::Tool { name: name.into(), brief: None });
        } else {
            for title in new_cards {
                entries.push(Entry::Tool { name: name.into(), brief: Some(title) });
            }
        }
        return;
    }
    if name != "propose_card" {
        return entries.push(tool(name, input));
    }
    let q = Suggestion::Waiting(call.to_owned());
    match entries.iter_mut().rev().find(|e| !matches!(e, Entry::Tool { name, brief } if !is_card_tool(name, brief.as_deref()))) {
        Some(Entry::Suggest(list)) => list.push(q),
        _ => entries.push(Entry::Suggest(vec![q])),
    }
}

/// 这一条工具调用在聊天列表里是不是画成一张卡片条（`create`，或带新建卡的 `compose`）。
pub fn is_card_tool(name: &str, brief: Option<&str>) -> bool {
    name == "create" || (name == "compose" && brief.is_some())
}

/// 当前会话能不能开多轮选取模式：系统「整理」会话和还没有用户发言的对话不开。
pub fn can_pick(session: Option<&kb_domain::Session>, entries: &[Entry]) -> bool {
    !session.is_some_and(|s| s.title == kb_domain::ORGANIZE_SESSION) && entries.iter().any(|e| matches!(e, Entry::User(_)))
}

/// 只显示工具确实创建、快照仍标为闪卡的笔记，状态随收下、撤销、删除刷新。
pub fn suggest_rows(items: &[Suggestion], links: &mut super::links::Links, snap: &Snapshot) -> Vec<(Id, bool)> {
    use kb_domain::deck;
    let mut seen = std::collections::HashSet::new();
    items.iter().filter_map(|s| {
        let id = match s {
            Suggestion::Short(n) => links.resolve(*n)?,
            Suggestion::Card(id) => *id,
            _ => return None,
        };
        let mark = deck::mark(snap, snap.nodes.get(&id)?)?;
        seen.insert(id).then_some((id, mark == deck::Mark::Card))
    }).collect()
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
    let region = node.and_then(|n| kb_domain::board::placed(snap, n.id).next()).map(|i| i.region);
    (title, region)
}

/// 一枚小片要显示的东西：（标题, 是不是框, 缩影上标题线的区域色）。id 已经不在快照里（卡删了、框没了）就是 None，不画。
/// 卡取它所在区域的色；框取名字、没有颜色（缩影是托盘）。
pub fn chip_of(id: Id, snap: &Snapshot, theme: &kb_theme::Theme) -> Option<(String, bool, Option<[f32; 4]>)> {
    if let Some(r) = snap.regions.get(&id) {
        return Some((crate::board_picker::shown(snap, &r.name).into(), true, None));
    }
    if let Some(inst) = snap.instance(id) {
        let region = snap.regions.get(&inst.region)?;
        return Some((crate::card_face::chip_title(snap.nodes.get(&inst.node).filter(|n| !n.status.retired())?), false, theme.region_solid(region.style.as_deref()).map(|c| c.0)));
    }
    let node = snap.nodes.get(&id).filter(|n| !n.status.retired())?;
    let color = kb_domain::board::placed(snap, id)
        .next()
        .and_then(|i| snap.regions.get(&i.region))
        .and_then(|r| theme.region_solid(r.style.as_deref()).map(|c| c.0));
    Some((crate::card_face::chip_title(node), false, color))
}

/// 会话列表里用户自己的对话（新的在前）：系统会话（整理）单独成组，不混在里面（`system_session`）。
pub fn user_sessions(sessions: &[kb_domain::Session]) -> Vec<&kb_domain::Session> {
    sessions.iter().rev().filter(|s| s.title != kb_domain::ORGANIZE_SESSION).collect()
}

/// 每日整理写的那个系统会话。
pub fn system_session(sessions: &[kb_domain::Session]) -> Option<&kb_domain::Session> {
    sessions.iter().find(|s| s.title == kb_domain::ORGANIZE_SESSION)
}

/// 今天的日期分隔文字。
pub fn day_mark() -> String {
    format!("今天 · {}", crate::dates::md(chrono::Local::now().date_naive()))
}

/// 选中的几轮（每轮开头的下标）→ (问, 答) 文本对，给提炼和 `keep` 共用。
pub fn turn_pairs(entries: &[Entry], starts: &[usize]) -> Vec<(String, String)> {
    starts
        .iter()
        .filter_map(|&i| {
            let Some(Entry::User(ask)) = entries.get(i) else { return None };
            let answer: Vec<&str> = entries[i + 1..].iter().take_while(|e| !matches!(e, Entry::User(_))).filter_map(|e| if let Entry::Ai(t) = e { Some(t.as_str()) } else { None }).collect();
            Some((ask.clone(), answer.join("\n\n")))
        })
        .collect()
}

/// 选中的几轮（每轮开头的下标）→ keep 命令的 turns：问 = 那句用户的话，答 = 到下一句用户的话之前所有 AI 文字，空行隔开。
pub fn turns(entries: &[Entry], starts: &[usize]) -> Vec<Value> {
    turn_pairs(entries, starts)
        .into_iter()
        .map(|(ask, answer)| serde_json::json!({ "ask": ask, "answer": answer }))
        .collect()
}
