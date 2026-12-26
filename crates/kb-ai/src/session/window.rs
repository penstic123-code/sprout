//! 一轮请求带哪些消息：开头定一次（`Window`），对话长了在新一轮开始前压缩（compact.rs）。会话循环（session.rs）只调这里。

use std::sync::atomic::AtomicBool;

use kb_command::{canvas_summary, shorten_lines};
use kb_domain::{Actor, Block, Id, Message, Role};

use super::Chat;
use crate::{board_context, compact, picks::Picks, provider::TurnRequest, settings::Task};

/// 一轮请求带的消息，开头定一次，整轮不变：seq 大于 `from` 的原文（不含装摘要的消息）。
/// `summary` = 最近一次压缩的摘要块和装它的那条消息的 seq：摘要放在第一条原文最前面；
/// seq 小于它的原文是压缩时留下的，前缀变过，思考块全部去掉；之后产生的照常回传。
pub(super) struct Window {
    pub(super) from: u64,
    pub(super) summary: Option<(Block, u64)>,
}

impl Window {
    /// 读会话现在的样子：`since` 之后，有压缩就从最近一次压缩点之后。
    pub(super) fn of(all: &[Message], since: u64) -> Window {
        let last = all.iter().rev().take_while(|m| m.seq > since).find_map(|m| compact::summary(m).map(|(upto, text)| (m.seq, upto, text)));
        match last {
            Some((at, upto, text)) => Window { from: upto, summary: Some((Block::Compact { upto, text: text.into() }, at)) },
            None => Window { from: since, summary: None },
        }
    }

    /// 请求里带的原文（不含装摘要的消息）。
    fn raw<'a>(&self, all: &'a [Message]) -> impl Iterator<Item = &'a Message> {
        let from = self.from;
        all.iter().filter(move |m| m.seq > from && compact::summary(m).is_none())
    }

    /// 上一次的摘要文字（再压缩时和新折叠的原文合成一份）。
    fn summary_text(&self) -> Option<&str> {
        self.summary.as_ref().and_then(|(b, _)| if let Block::Compact { text, .. } = b { Some(text.as_str()) } else { None })
    }
}

impl Chat {
    /// 本轮请求带的消息：开头定一次，整轮工具循环不变。先看要不要压缩，再在用户那句话前面附上目标白板的概要（有变化才附），写进会话。
    /// `since` = Some：模型那边只记得 seq 大于它的消息（本机 CLI 的续聊），概要按它算要发完整还是变化。
    pub(super) fn open(&self, session: Id, text: &str, picks: &Picks, since: Option<u64>, cancel: &AtomicBool) -> Result<Window, String> {
        let mut all = self.engine.store().messages(session).map_err(|e| e.to_string())?;
        if self.compact(session, &all, cancel)? {
            all = self.engine.store().messages(session).map_err(|e| e.to_string())?;
        }
        let w = since.map_or_else(|| Window::of(&all, self.since), |from| Window { from, summary: None });
        let sent: Vec<&str> = w.raw(&all).flat_map(|m| &m.blocks).filter_map(|b| if let Block::Context { text } = b { Some(text.as_str()) } else { None }).collect();
        // 概要写的"当前白板"就是目标白板（星芒片）：只有一块，AI 不会拿到两块打架的白板。
        let (snap, settings) = (self.engine.store().snapshot(), self.engine.settings());
        let canvas = picks.target.and_then(|t| t.board(&snap, settings));
        let lines = shorten_lines(&canvas_summary(&snap, settings, canvas, settings.summary.max_items), self.engine.store())?;
        // Picks 每条都带：目标白板那一句每条都要交给模型（选中的小片可以空）。
        let picked = picks.block(self.engine.store(), self.engine.settings())?;
        let blocks: Vec<Block> = board_context::context(&sent, &lines).map(|text| Block::Context { text }).into_iter().chain([Block::Text { text: text.into() }, picked]).collect();
        self.append(session, &[(Role::User, &blocks[..])], Actor::User)?;
        Ok(w)
    }

    /// 上一次请求的总输入超过 `[ai.compact] at_tokens` 就压缩：最近 `keep_turns` 轮之前的原文连同上一次的摘要，
    /// 交给例行活模型写成新摘要，追加一条消息。返回压了没有。摘要请求失败不拦这一轮：照旧带全部原文，下一轮再试。
    fn compact(&self, session: Id, all: &[Message], cancel: &AtomicBool) -> Result<bool, String> {
        let Some(provider) = &self.compactor else { return Ok(false) };
        let last = self.engine.store().last_usage(session, self.task.name()).map_err(|e| e.to_string())?;
        if last.is_none_or(|t| t.input + t.cache_write + t.cache_read <= self.ai.compact.at_tokens) {
            return Ok(false);
        }
        let w = Window::of(all, self.since);
        let raw: Vec<Message> = w.raw(all).cloned().collect();
        let Some(n) = compact::fold_count(&raw, self.ai.compact.keep_turns) else { return Ok(false) };
        let (block, used) = match compact::summarize(provider.as_ref(), w.summary_text(), &raw[..n], self.ai.compact.clip_chars, cancel) {
            Ok(r) => r,
            Err(e) => {
                eprintln!("压缩摘要失败：{e}");
                return Ok(false);
            }
        };
        if let Some(tokens) = used {
            self.record(session, Task::Routine, provider.model(), tokens);
        }
        let Some(block) = block else { return Ok(false) };
        self.append(session, &[(Role::Assistant, &[block][..])], Actor::Ai)?;
        Ok(true)
    }

    pub(super) fn request(&self, session: Id, w: &Window) -> Result<TurnRequest, String> {
        let all = self.engine.store().messages(session).map_err(|e| e.to_string())?;
        let kept_before = w.summary.as_ref().map_or(0, |(_, at)| *at);
        let mut history: Vec<(Role, Vec<Block>)> = w
            .raw(&all)
            .map(|m| (m.role, m.blocks.iter().filter(|b| !(m.seq < kept_before && matches!(b, Block::Thinking { .. }))).cloned().collect()))
            .collect();
        // 摘要和第一条原文（一定是用户发话）合成一条用户消息：开头是用户消息，也不会有两条连着的同角色消息。
        if let Some((block, _)) = &w.summary {
            history[0].1.insert(0, block.clone());
        }
        Ok(TurnRequest { system: self.system.clone(), tools: self.tools.clone(), history })
    }
}
