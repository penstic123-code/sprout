//! 脚本化的假模型：按预先写好的步骤吐出文字和工具调用。测试和没有密钥时用，不联网。

use std::{
    collections::VecDeque,
    sync::{atomic::AtomicBool, Mutex},
    time::{SystemTime, UNIX_EPOCH},
};

use kb_domain::Block;
use serde_json::{json, Value};

use crate::provider::{ModelEvent, ModelError, ModelProvider, Stop, TurnRequest};

pub struct Fake {
    /// 每次调用取走一轮；用完后每次只回一句话。
    rounds: Mutex<VecDeque<Vec<ModelEvent>>>,
}

pub fn text(t: &str) -> ModelEvent {
    ModelEvent::Text(t.into())
}

pub fn call(id: &str, name: &str, input: Value) -> ModelEvent {
    ModelEvent::Block(Block::ToolUse { id: id.into(), name: name.into(), input: input.to_string() })
}

impl Fake {
    pub fn new(rounds: Vec<Vec<ModelEvent>>) -> Fake {
        Fake { rounds: Mutex::new(rounds.into()) }
    }

    /// 默认脚本：建两张卡、放到白板、连一条线、嵌入白板，然后说一句收尾的话。
    /// 标题带一个时间尾巴，同一个知识库里反复跑也不会重名（连线按标题找卡）。
    pub fn demo() -> Fake {
        let tag = SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| d.as_millis() % 100_000);
        let (a, b) = (format!("示例想法 {tag}"), format!("示例例子 {tag}"));
        Fake::new(vec![
            vec![
                text("我建两张卡并连起来。"),
                call("f1", "create", json!({ "title": a, "body": "假模型建的第一张卡。" })),
                call("f2", "create", json!({ "title": b, "body": "假模型建的第二张卡。" })),
                call("f3", "place", json!({ "node": a, "region": "main", "pos": [0.0, 0.0] })),
                call("f4", "place", json!({ "node": b, "region": "main", "pos": [260.0, 0.0] })),
                call("f5", "connect", json!({ "from": b, "to": a, "type": "example_of" })),
                call("f6", "embed", json!({ "canvas_id": "main" })),
            ],
            vec![text("做好了：两张草稿卡，一条 example_of 关系。")],
        ])
    }
}

impl ModelProvider for Fake {
    fn name(&self) -> &str {
        "fake"
    }

    fn stream(&self, _req: &TurnRequest, _cancel: &AtomicBool, emit: &mut dyn FnMut(ModelEvent)) -> Result<Stop, ModelError> {
        let round = self.rounds.lock().expect("脚本锁").pop_front().unwrap_or_else(|| vec![text("（脚本已用完）")]);
        let uses_tool = round.iter().any(|e| matches!(e, ModelEvent::Block(Block::ToolUse { .. })));
        round.into_iter().for_each(&mut *emit);
        Ok(if uses_tool { Stop::ToolUse } else { Stop::EndTurn })
    }
}
