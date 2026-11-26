//! 隐藏联系的第一步：给新卡和改过的卡写概念和要点（design/organize.md「每日整理里的位置」、tokens.md 第 6 节）。
//! 一个不带工具的 routine 请求批量写：每张卡回一行 `#序号 | 要点 | 概念 | 概念`，要点和概念一个请求写完。
//! 不进会话、不进操作日志；概念存进 concept 表、要点存进 gist 表，都只给 AI 看。
//! 向量不在这里算（kb-ai 不碰向量）：写完调 `Store::embed_concepts`，由检索那边在这条线程上算。

use std::{collections::{HashMap, HashSet}, sync::atomic::AtomicBool};

use kb_command::{Engine, TOPIC_KIND};
use kb_domain::{Id, Node};

use crate::{
    organize_ask::ask,
    provider::{ModelError, ModelProvider},
    settings::OrganizeSettings,
};

const PROMPT: &str = include_str!("../../../assets/prompts/organize_concepts.md");
/// 请求第一行；假模型靠它认出这是写概念的请求。
pub const HEAD: &str = "写概念";

/// 请求材料：每张卡一块，序号是这个请求里的第几张。
fn material(cards: &[&Node], body_chars: usize, concepts: bool) -> String {
    let mut out = String::from(HEAD);
    if !concepts {
        out.push_str("
只写要点，不写概念。");
    }
    for (i, n) in cards.iter().enumerate() {
        out.push_str(&format!("\n\n#{} {}\n{}", i + 1, n.title, n.body.chars().take(body_chars).collect::<String>()));
    }
    out
}

/// 读回复：序号 -> (要点, 概念)，概念最多 `max` 条、空的省掉，没有要点的行丢掉。认不出的行也丢掉，那张卡下次整理再写。
fn parse(reply: &str, max: usize) -> HashMap<usize, (String, Vec<String>)> {
    reply
        .lines()
        .filter_map(|l| {
            let mut cells = l.trim().strip_prefix('#')?.split('|').map(str::trim);
            let n = cells.next()?.parse().ok()?;
            let gist = cells.next().filter(|g| !g.is_empty())?.to_string();
            Some((n, (gist, cells.filter(|t| !t.is_empty()).take(max).map(String::from).collect())))
        })
        .collect()
}

/// 给新卡和改过的卡分批请模型写概念和要点，返回这一轮写了概念的卡；要点归 `[organize] gist`、概念归 `[organize.hidden] enabled`，哪个开就只要哪个，都关不请模型；表里已不是活卡的行顺手删。写完让检索补上缺的向量。
/// 候选 = 哈希和表里不同、而且是新卡（`fresh`，上次整理之后新建或改过的草稿，整理议程用的同一份）或表里本来就有它的概念（改过的）：
/// 旧笔记不补写（表空时不会把全库都送出去）。取消（关窗口）就把已写好的存下、停在这里。
pub(crate) fn write(engine: &Engine, provider: &dyn ModelProvider, settings: &OrganizeSettings, session: Id, fresh: &[Id], cancel: &AtomicBool) -> Vec<Id> {
    let s = &settings.hidden;
    if !settings.gist && !s.enabled {
        return Vec::new();
    }
    // 概念关着时请求只要要点；回复里多出来的概念照样按 0 条截掉。
    let max = if s.enabled { s.concepts } else { 0 };
    let store = engine.store();
    let snap = store.snapshot();
    let have = store.concept_hashes().unwrap_or_else(|e| {
        eprintln!("概念表读不了，这轮不写概念：{e}");
        // 读不了就当表是空的：只有新卡会写。
        HashMap::new()
    });
    // 主题卡是整理自己写的概要，已合并、已取代的卡不再参与；排序让每次分批一样。
    let mut live: Vec<&Node> = snap.nodes.values().filter(|n| n.kind != TOPIC_KIND && !n.status.retired()).collect();
    live.sort_by_key(|n| n.id);
    let stale: Vec<&Node> = live.iter().copied().filter(|n| have.get(&n.id) != Some(&n.text_hash()) && (have.contains_key(&n.id) || fresh.contains(&n.id))).collect();
    let alive: HashSet<Id> = live.iter().map(|n| n.id).collect();
    let remove: Vec<Id> = have.keys().filter(|id| !alive.contains(id)).copied().collect();
    let (mut put, mut gists) = (Vec::new(), Vec::new());
    for batch in stale.chunks(s.batch) {
        let reply = match ask(store, provider, PROMPT, material(batch, s.body_chars, s.enabled), session, cancel) {
            Ok(r) => r,
            Err(ModelError::Cancelled) => break,
            Err(e) => {
                eprintln!("写概念出错，这一批和后面的留给下次：{e}");
                break;
            }
        };
        let mut got = parse(&reply, max);
        for (i, n) in batch.iter().enumerate() {
            let Some((gist, concepts)) = got.remove(&(i + 1)) else { continue };
            if settings.gist {
                gists.push((n.id, n.text_hash(), provider.model().to_string(), gist));
            }
            // 只有要点没有概念的卡不进概念表：它没有可比的道理。
            if !concepts.is_empty() {
                put.push((n.id, n.text_hash(), provider.model().to_string(), concepts));
            }
        }
    }
    let written: Vec<Id> = put.iter().map(|p| p.0).collect();
    // 出错前写好的批次照样存：花过的钱不白费。
    if let Err(e) = store.put_gists(gists, remove.clone()) {
        eprintln!("要点存不进表：{e}");
    }
    if let Err(e) = store.put_concepts(put, remove) {
        eprintln!("概念存不进表：{e}");
        return Vec::new();
    }
    // 概念是附加功能：向量算不出来（模型没加载好等）不挡整理，缺的向量下次整理再补。
    if let Err(e) = store.embed_concepts() {
        eprintln!("概念向量没算成：{e}");
    }
    written
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parse_keeps_listed_cards_and_caps() {
        let got = parse("#1 | 要一 | 甲 | 乙 | 丙 | 丁
#3 | 要三
#2 |
乱写的一行", 3);
        assert_eq!(got.len(), 2);
        assert_eq!(got[&1], ("要一".to_string(), vec!["甲".into(), "乙".into(), "丙".into()]));
        assert_eq!(got[&3], ("要三".to_string(), Vec::new()));
    }
}
