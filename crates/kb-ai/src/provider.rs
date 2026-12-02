//! 模型接入的形状（extending.md `ModelProvider`）：一轮请求进，事件流出。
//! 同步接口：provider 在调用线程里阻塞读流，事件经回调推出；会话循环自己开线程，所以调用方不会被卡住。

use std::{fmt, sync::atomic::AtomicBool};

use kb_domain::{Block, Role, Tokens};
use serde_json::Value;

/// 给模型看的一个工具：定义在命令层，AI 和 MCP 共用。
pub use kb_command::ToolSpec as ToolDef;

/// 一轮请求 = 系统提示 + 工具定义 + 最近消息。系统提示只放静态的提示文件，会变的白板概要在消息里（`Block::Context`）。
pub struct TurnRequest {
    pub system: String,
    pub tools: Vec<ToolDef>,
    pub history: Vec<(Role, Vec<Block>)>,
}

#[derive(Clone, Debug, PartialEq)]
pub enum ModelEvent {
    /// 文字增量，追加到当前 TextBlock。
    Text(String),
    /// 一个收齐的块：`ToolUse`，或 provider 要原样带回去的 `Thinking`。
    Block(Block),
    /// 这次请求的用量，请求正常结束时发一次（design/tokens.md 第 7 节）。
    Usage(Tokens),
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Stop {
    EndTurn,
    ToolUse,
    MaxTokens,
    /// 被安全分类器拒绝。
    Refusal,
}

/// 调用失败的几种样子；会话循环把它们变成状态事件。
#[derive(Clone, PartialEq, Debug)]
pub enum ModelError {
    NoKey,
    /// 密钥被拒（401 / 403）。
    Auth,
    Offline,
    Timeout,
    Cancelled,
    /// 服务端报错或流格式不对。
    Api(String),
}

impl fmt::Display for ModelError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::NoKey => f.write_str("没有密钥"),
            Self::Auth => f.write_str("密钥无效"),
            Self::Offline => f.write_str("连不上网络"),
            Self::Timeout => f.write_str("超时"),
            Self::Cancelled => f.write_str("已取消"),
            Self::Api(m) => write!(f, "接口错误：{m}"),
        }
    }
}

pub trait ModelProvider: Send + Sync {
    fn name(&self) -> &str;
    /// 具体的模型名（记进 AI 提议的关系来源）；假模型就用名字。
    fn model(&self) -> &str {
        self.name()
    }
    /// 跑一轮：事件经 `emit` 推出，返回结束原因。`cancel` 被置位就尽快返回 `Cancelled`。
    fn stream(&self, req: &TurnRequest, cancel: &AtomicBool, emit: &mut dyn FnMut(ModelEvent)) -> Result<Stop, ModelError>;
}

/// 读用量字段（Claude 接口和 Claude Code 的流是同一种写法，官方 prompt-caching 文档 2026-11-25）：
/// 三项输入 + 输出，都是到此为止的累计值，出现就覆盖先到的。
pub(crate) fn read_usage(u: &Value, t: &mut Tokens) {
    for (key, slot) in [("input_tokens", &mut t.input), ("cache_creation_input_tokens", &mut t.cache_write), ("cache_read_input_tokens", &mut t.cache_read), ("output_tokens", &mut t.output)] {
        if let Some(n) = u[key].as_u64() {
            *slot = n;
        }
    }
}

/// 不带工具的一次问答：发一段材料，收整段文字回复和这次的用量（压缩摘要、整理里写概念和判断隐藏联系共用）。
/// 思考块只属于这次请求，不收。
pub(crate) fn ask_text(provider: &dyn ModelProvider, system: &str, material: String, cancel: &AtomicBool) -> Result<(String, Option<Tokens>), ModelError> {
    let req = TurnRequest { system: system.into(), tools: Vec::new(), history: vec![(Role::User, vec![Block::Text { text: material }])] };
    let (mut reply, mut used) = (String::new(), None);
    provider.stream(&req, cancel, &mut |ev| match ev {
        ModelEvent::Text(t) => reply.push_str(&t),
        ModelEvent::Usage(t) => used = Some(t),
        ModelEvent::Block(_) => {}
    })?;
    Ok((reply, used))
}
