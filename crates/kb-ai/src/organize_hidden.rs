//! 隐藏联系的第二步：把这轮写了概念的卡拿去找"概念近、正文远"的卡对（检索那边，`Store::hidden_pairs`），
//! 一个 routine 请求批量判断留不留、写一句理由，留下的用 `suggest`（actor ai，类型 `parallels`）写成建议，理由进 `evidence`。
//! 每张卡的建议上限、替换最弱、拒绝记忆都是 `suggest` 自己的规矩。概念只给判断请求看（那是模型），不写进任何别处。

use std::sync::atomic::AtomicBool;

use kb_command::{Ctx, Engine};
use kb_domain::{Actor, HiddenPair, HiddenQuery, Id};
use serde_json::json;

use crate::{organize_ask::ask, provider::{ModelError, ModelProvider}, settings::HiddenSettings};

const PROMPT: &str = include_str!("../../../assets/prompts/organize_hidden.md");
/// 请求第一行；假模型靠它认出这是判断联系的请求。
pub const HEAD: &str = "判断联系";
const KIND: &str = "parallels";

fn material(engine: &Engine, pairs: &[HiddenPair], chars: usize) -> String {
    let snap = engine.store().snapshot();
    let card = |tag: &str, id: Id, concepts: &[String]| {
        let n = &snap.nodes[&id];
        let first = n.body.lines().find(|l| !l.trim().is_empty()).unwrap_or("").chars().take(chars).collect::<String>();
        format!("{tag}：{}\n开头：{first}\n要点：{}", n.title, concepts.join("；"))
    };
    let mut out = String::from(HEAD);
    for (i, p) in pairs.iter().enumerate() {
        out.push_str(&format!("\n\n#{}\n{}\n{}", i + 1, card("甲", p.from, &p.from_concepts), card("乙", p.to, &p.to_concepts)));
    }
    out
}

/// 读回复：序号 -> (把握, 理由)，只要"留"的；认不出的行丢掉。
fn parse(reply: &str, reason_chars: usize) -> Vec<(usize, f32, String)> {
    reply
        .lines()
        .filter_map(|l| {
            let mut cells = l.trim().strip_prefix('#')?.split('|').map(str::trim);
            let n = cells.next()?.parse().ok()?;
            (cells.next()? == "留").then_some(())?;
            let confidence = cells.next()?.parse().ok()?;
            let reason: String = cells.next()?.chars().take(reason_chars).collect();
            (!reason.is_empty()).then_some((n, confidence, reason))
        })
        .collect()
}

/// 返回写入的操作 id，调用方并进这一轮的撤销组。`sources` 是这轮写了概念的卡。取消（关窗口）就什么也不写。
pub(crate) fn propose(engine: &Engine, provider: &dyn ModelProvider, s: &HiddenSettings, session: Id, sources: &[Id], cancel: &AtomicBool) -> Result<Vec<String>, String> {
    let q = HiddenQuery { concept_min: s.concept_min, body_max: s.body_max, per_card: s.per_card };
    let pairs = if s.enabled && !sources.is_empty() { engine.store().hidden_pairs(sources, &q).map_err(|e| e.to_string())? } else { Vec::new() };
    if pairs.is_empty() {
        return Ok(Vec::new());
    }
    let reply = match ask(engine.store(), provider, PROMPT, material(engine, &pairs, s.body_chars), session, cancel) {
        Ok(r) => r,
        Err(ModelError::Cancelled) => return Ok(Vec::new()),
        Err(e) => return Err(e.to_string()),
    };
    let ctx = Ctx { session: Some(session.to_string()), model: Some(provider.model().to_string()), ..Ctx::new(Actor::Ai) };
    let mut ops = Vec::new();
    for (n, confidence, evidence) in parse(&reply, s.reason_chars) {
        // 序号是模型写的：0 或超出范围的行丢掉。
        let Some(p) = n.checked_sub(1).and_then(|i| pairs.get(i)) else { continue };
        let args = json!({ "from": p.from, "to": p.to, "type": KIND, "confidence": confidence, "evidence": evidence });
        // 被拒绝、已达建议上限等都只是这条不写。
        if let Ok(v) = engine.exec("suggest", args, &ctx) {
            ops.extend(v["op"].as_str().map(String::from));
        }
    }
    Ok(ops)
}
