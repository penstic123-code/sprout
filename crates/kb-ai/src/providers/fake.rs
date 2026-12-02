//! 脚本化的假模型：按预先写好的步骤吐出文字和工具调用。只给 `--fake` 和测试用（不联网）；软件里没有可用连接时不造它，更不拿它改用户的库。

use std::{
    collections::VecDeque,
    sync::{atomic::AtomicBool, Mutex},
    time::{SystemTime, UNIX_EPOCH},
};

use kb_domain::{Block, Tokens};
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
        Fake::demo_tagged(SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| d.as_millis() % 100_000))
    }

    /// 同 `demo`，尾巴由调用方给（离屏截图用固定的，两遍出来的图才一样）。
    pub fn demo_tagged(tag: u128) -> Fake {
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

    /// 会画画的脚本：建两张卡，给第一张画框、从它画一条带手写字的箭头到第二张、在第二张角上贴颗星，最后说一句。
    /// 演示 AI 用 draw 批注白板（design/ink.md）；标题带时间尾巴，理由同 demo。
    pub fn draw() -> Fake {
        let tag = SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| d.as_millis() % 100_000);
        let (a, b) = (format!("关键结论 {tag}"), format!("支撑例子 {tag}"));
        Fake::new(vec![
            vec![
                text("我把重点圈出来，再连到例子上。"),
                call("d1", "create", json!({ "title": a, "body": "假模型建的结论。" })),
                call("d2", "create", json!({ "title": b, "body": "假模型建的例子。" })),
                call("d3", "place", json!({ "node": a, "region": "main", "pos": [0.0, 0.0] })),
                call("d4", "place", json!({ "node": b, "region": "main", "pos": [420.0, 60.0] })),
                call("d5", "draw", json!({ "shape": "box", "target": a, "brush": "pencil" })),
                call("d6", "draw", json!({ "shape": "arrow", "from": a, "to": b, "note": "看这个例子", "color": "coral" })),
                call("d7", "draw", json!({ "shape": "sticker", "name": "star", "target": b })),
            ],
            vec![text("圈好了：结论加了框，箭头指向例子，例子上贴了颗星。")],
        ])
    }
}

/// 假模型的用量：按字节数粗估（约 4 字节一个 token），不算缓存。只为离线时用量表和压缩的触发有数可看。
pub(super) fn estimate(req: &TurnRequest, output_bytes: usize) -> Tokens {
    let input = req.system.len() + format!("{:?}{:?}", req.tools, req.history).len();
    Tokens { input: (input / 4) as u64, output: (output_bytes / 4) as u64, ..Tokens::default() }
}

impl ModelProvider for Fake {
    fn name(&self) -> &str {
        "fake"
    }

    fn stream(&self, req: &TurnRequest, _cancel: &AtomicBool, emit: &mut dyn FnMut(ModelEvent)) -> Result<Stop, ModelError> {
        let round = self.rounds.lock().expect("脚本锁").pop_front().unwrap_or_else(|| vec![text("（脚本已用完）")]);
        let uses_tool = round.iter().any(|e| matches!(e, ModelEvent::Block(Block::ToolUse { .. })));
        let output = round.iter().map(|e| format!("{e:?}").len()).sum::<usize>();
        round.into_iter().for_each(&mut *emit);
        emit(ModelEvent::Usage(estimate(req, output)));
        Ok(if uses_tool { Stop::ToolUse } else { Stop::EndTurn })
    }
}
