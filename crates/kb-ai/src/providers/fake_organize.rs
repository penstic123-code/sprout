//! 整理用的假模型：没有密钥、测试时跑整理会话。不靠固定脚本，而是看历史走到哪一步：
//! 没有工具结果 -> list 草稿；拿到列表 -> 全部转正，前两张之间提议一条 related；做完 -> 一段摘要。

use std::sync::atomic::AtomicBool;

use kb_domain::{Block, Role};
use serde_json::{json, Value};

use crate::{
    provider::{ModelError, ModelEvent, ModelProvider, Stop, TurnRequest},
    providers::{call, text},
};

pub struct FakeOrganize;

impl ModelProvider for FakeOrganize {
    fn name(&self) -> &str {
        "fake-organize"
    }

    fn stream(&self, req: &TurnRequest, _cancel: &AtomicBool, emit: &mut dyn FnMut(ModelEvent)) -> Result<Stop, ModelError> {
        // 只看本次整理（最后一句开场白之后）的工具结果："整理"会话天天续写，历史里还有前几天的。
        let kickoff = req.history.iter().rposition(|(role, bs)| *role == Role::User && !bs.iter().any(|b| matches!(b, Block::ToolResult { .. }))).map_or(0, |i| i + 1);
        let results: Vec<&str> = req.history[kickoff..].iter().flat_map(|(_, bs)| bs).filter_map(|b| if let Block::ToolResult { output, .. } = b { Some(output.as_str()) } else { None }).collect();
        let events = match results.first() {
            None => vec![call("o0", "list", json!({ "status": "draft" }))],
            Some(first) if results.len() == 1 => {
                let v: Value = serde_json::from_str(first).unwrap_or_default();
                let ids: Vec<String> = v["nodes"].as_array().into_iter().flatten().filter_map(|n| n["id"].as_str().map(String::from)).collect();
                let mut ev: Vec<ModelEvent> = ids.iter().enumerate().map(|(i, id)| call(&format!("o{}", i + 1), "patch", json!({ "node": id, "status": "confirmed" }))).collect();
                if let [a, b, ..] = ids.as_slice() {
                    ev.push(call("os", "suggest", json!({ "from": a, "to": b, "type": "related", "confidence": 0.6, "evidence": "两张卡写的是同一件事" })));
                }
                ev
            }
            Some(_) => {
                emit(text("整理完成：草稿已转正，相近的卡提议了关系。"));
                return Ok(Stop::EndTurn);
            }
        };
        events.into_iter().for_each(&mut *emit);
        Ok(Stop::ToolUse)
    }
}
