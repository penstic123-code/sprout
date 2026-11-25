//! 整理用的假模型：没有密钥、测试时跑整理会话。不靠固定脚本，而是看这一步的开场白和走到哪：
//! 第一步（连接）：没有工具结果 -> list 草稿；拿到列表 -> 全部转正，前两张之间提议一条 related；做完 -> 一句摘要。
//! 第二步（材料以 organize_agenda::HEAD 开头）：标成"很像"的卡片对 -> merge（留旧卡）；每个主题 -> propose_topic；
//! 做完 -> 一句摘要。

use std::sync::atomic::AtomicBool;

use kb_domain::{Block, Role};
use serde_json::{json, Value};

use crate::{
    organize_agenda::HEAD,
    provider::{ModelError, ModelEvent, ModelProvider, Stop, TurnRequest},
    providers::{call, fake::estimate, text},
};

pub struct FakeOrganize;

/// 第二步：照材料做判断。
fn judge(agenda: &Value) -> Vec<ModelEvent> {
    let pairs = agenda["pairs"].as_array().into_iter().flatten().filter(|p| p["likely_duplicate"] == true);
    let merges = pairs.enumerate().map(|(i, p)| call(&format!("m{i}"), "merge", json!({ "keep": p["old"], "drop": p["new"] })));
    let topics = agenda["topics"].as_array().into_iter().flatten().enumerate().map(|(i, t)| {
        let members: Vec<&Value> = t["members"].as_array().into_iter().flatten().map(|m| &m["id"]).collect();
        let mut args = match (t["topic"].as_str(), t["hub"]["id"].as_str()) {
            (Some(id), _) => json!({ "topic": id, "summary": "成员有变化。", "members": members }),
            (None, Some(hub)) => json!({ "topic": hub, "members": members }),
            (None, None) => json!({ "title": format!("主题 {}", i + 1), "summary": "这几张卡互相引用。", "members": members }),
        };
        // 拆分出来的新块带上原主题（没有就不写，空值过不了参数检查）。
        if let (Some(from), None) = (t["split_of"].as_str(), t["topic"].as_str()) {
            args["split_of"] = json!(from);
        }
        call(&format!("t{i}"), "propose_topic", args)
    });
    merges.chain(topics).collect()
}

impl ModelProvider for FakeOrganize {
    fn name(&self) -> &str {
        "fake-organize"
    }

    fn stream(&self, req: &TurnRequest, _cancel: &AtomicBool, emit: &mut dyn FnMut(ModelEvent)) -> Result<Stop, ModelError> {
        // 只看这一步（最后一句开场白之后）的工具结果："整理"会话天天续写，历史里还有前几天的和上一步的。
        let at = req.history.iter().rposition(|(role, bs)| *role == Role::User && !bs.iter().any(|b| matches!(b, Block::ToolResult { .. })));
        let opener: String = at.map(|i| &req.history[i].1).into_iter().flatten().filter_map(|b| if let Block::Text { text } = b { Some(text.as_str()) } else { None }).collect();
        let kickoff = at.map_or(0, |i| i + 1);
        let results: Vec<&str> = req.history[kickoff..].iter().flat_map(|(_, bs)| bs).filter_map(|b| if let Block::ToolResult { output, .. } = b { Some(output.as_str()) } else { None }).collect();
        let events = match (opener.strip_prefix(HEAD), results.first()) {
            (Some(agenda), None) => judge(&serde_json::from_str(agenda.trim()).unwrap_or_default()),
            (None, None) => vec![call("o0", "list", json!({ "status": "draft" }))],
            (None, Some(first)) if results.len() == 1 => {
                let v: Value = serde_json::from_str(first).unwrap_or_default();
                let mut ids: Vec<String> = v["nodes"].as_array().into_iter().flatten().filter_map(|n| n["id"].as_str().map(String::from)).collect();
                // 按 id（即新建顺序）排，提议哪两张每次都一样。
                ids.sort();
                let mut ev: Vec<ModelEvent> = ids.iter().enumerate().map(|(i, id)| call(&format!("o{}", i + 1), "patch", json!({ "node": id, "status": "confirmed" }))).collect();
                if let [a, b, ..] = ids.as_slice() {
                    ev.push(call("os", "suggest", json!({ "from": a, "to": b, "type": "related", "confidence": 0.6, "evidence": "两张卡写的是同一件事" })));
                }
                ev
            }
            _ => vec![],
        };
        // 和 Fake 一样发一个粗估的用量，离线时整理两步的用量表也有数可看。
        let (events, stop) = if events.is_empty() {
            (vec![text(if opener.starts_with(HEAD) { "去重和主题看完了，大改动等你确认。" } else { "草稿已转正，相近的卡提议了关系。" })], Stop::EndTurn)
        } else {
            (events, Stop::ToolUse)
        };
        let output = events.iter().map(|e| format!("{e:?}").len()).sum::<usize>();
        events.into_iter().for_each(&mut *emit);
        emit(ModelEvent::Usage(estimate(req, output)));
        Ok(stop)
    }
}
