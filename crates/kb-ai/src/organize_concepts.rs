//! 隐藏联系的第一步：给新卡和改过的卡写概念（design/organize.md「每日整理里的位置」）。
//! 一个不带工具的 routine 请求批量写：每张卡回一行 `#序号 | 概念 | 概念`。要点（tokens.md 第 6 节 T6）还没做；
//! 做的时候让它在同一个请求里多回一列要点，不另起一遍。不进会话、不进操作日志；概念只存进 concept 表，对人隐形。
//! 向量不在这里算（kb-ai 不碰向量）：写完调 `Store::embed_concepts`，由检索那边在这条线程上算。

use std::{collections::{HashMap, HashSet}, sync::atomic::AtomicBool};

use kb_command::{Engine, TOPIC_KIND};
use kb_domain::{fnv64, Block, Id, Node, Role, Usage};

use crate::{
    provider::{ModelError, ModelEvent, ModelProvider, TurnRequest},
    settings::{HiddenSettings, Task},
};

const PROMPT: &str = include_str!("../../../assets/prompts/organize_concepts.md");
/// 请求第一行；假模型靠它认出这是写概念的请求。
pub const HEAD: &str = "写概念";

/// 卡的"标题 + 正文"哈希：和表里的比，不同就该重写。
fn hash(n: &Node) -> u64 {
    fnv64(&format!("{}\n{}", n.title, n.body))
}

/// 请求材料：每张卡一块，序号是这个请求里的第几张。
fn material(cards: &[&Node], body_chars: usize) -> String {
    let mut out = String::from(HEAD);
    for (i, n) in cards.iter().enumerate() {
        out.push_str(&format!("\n\n#{} {}\n{}", i + 1, n.title, n.body.chars().take(body_chars).collect::<String>()));
    }
    out
}

/// 读回复：序号 -> 概念（最多 `max` 条，空的省掉）。认不出的行丢掉，那张卡下次整理再写。
fn parse(reply: &str, max: usize) -> HashMap<usize, Vec<String>> {
    reply
        .lines()
        .filter_map(|l| {
            let mut cells = l.trim().strip_prefix('#')?.split('|').map(str::trim);
            let n = cells.next()?.parse().ok()?;
            let texts: Vec<String> = cells.filter(|t| !t.is_empty()).take(max).map(String::from).collect();
            (!texts.is_empty()).then_some((n, texts))
        })
        .collect()
}

/// 找出哈希和表里不同的卡，分批请模型写概念；表里已不是活卡的行顺手删。写完让检索补上缺的向量。
/// 取消（关窗口）就把已写好的存下、停在这里。
pub(crate) fn write(engine: &Engine, provider: &dyn ModelProvider, s: &HiddenSettings, session: Id, cancel: &AtomicBool) -> Result<(), String> {
    if !s.enabled {
        return Ok(());
    }
    let store = engine.store();
    let snap = store.snapshot();
    let have = store.concept_hashes().map_err(|e| e.to_string())?;
    // 主题卡是整理自己写的概要，已合并、已取代的卡不再参与；排序让每次分批一样。
    let mut live: Vec<&Node> = snap.nodes.values().filter(|n| n.kind != TOPIC_KIND && !n.status.retired()).collect();
    live.sort_by_key(|n| n.id);
    let stale: Vec<&Node> = live.iter().copied().filter(|n| have.get(&n.id) != Some(&hash(n))).collect();
    let alive: HashSet<Id> = live.iter().map(|n| n.id).collect();
    let remove: Vec<Id> = have.keys().filter(|id| !alive.contains(id)).copied().collect();
    let mut put = Vec::new();
    let mut failed = None;
    for batch in stale.chunks(s.batch) {
        let req = TurnRequest { system: PROMPT.into(), tools: Vec::new(), history: vec![(Role::User, vec![Block::Text { text: material(batch, s.body_chars) }])] };
        let (mut reply, mut used) = (String::new(), None);
        let done = provider.stream(&req, cancel, &mut |ev| match ev {
            ModelEvent::Text(t) => reply.push_str(&t),
            ModelEvent::Usage(t) => used = Some(t),
            ModelEvent::Block(_) => {}
        });
        if let Some(tokens) = used {
            // 用量丢了就丢了（ownership.md），不为它中断。
            let usage = Usage { session, task: Task::Routine.name().into(), model: provider.model().into(), tokens };
            if let Err(e) = store.add_usage(usage) {
                eprintln!("add_usage failed: {e}");
            }
        }
        match done {
            Ok(_) => {}
            Err(ModelError::Cancelled) => break,
            Err(e) => {
                failed = Some(e.to_string());
                break;
            }
        }
        let mut got = parse(&reply, s.concepts);
        put.extend(batch.iter().enumerate().filter_map(|(i, n)| Some((n.id, hash(n), provider.model().to_string(), got.remove(&(i + 1))?))));
    }
    // 出错前写好的批次照样存：花过的钱不白费。
    store.put_concepts(put, remove).map_err(|e| e.to_string())?;
    store.embed_concepts().map_err(|e| e.to_string())?;
    failed.map_or(Ok(()), Err)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parse_keeps_listed_cards_and_caps() {
        let got = parse("#1 | 甲 | 乙 | 丙 | 丁\n#3 | 戊\n#2 |\n乱写的一行", 3);
        assert_eq!(got.len(), 2);
        assert_eq!(got[&1], ["甲", "乙", "丙"]);
        assert_eq!(got[&3], ["戊"]);
    }
}
