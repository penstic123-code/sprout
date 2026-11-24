//! 消息内容块（plan.md 7）。新块类型加在这里。

use serde::{Deserialize, Serialize};

use crate::Id;

#[derive(Clone, PartialEq, Debug, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum Block {
    Text { text: String },
    /// 聊天里嵌入的白板：区域 id + 当时的版本号。
    CanvasRef { canvas_id: Id, rev: u64 },
    ProgressRef { component_id: Id, rev: u64 },
    /// 模型调用的工具。`input` 是参数的 JSON 文本（domain 不依赖 serde_json）。
    ToolUse { id: String, name: String, input: String },
    /// 模型的思考块（含签名），界面不显示；下一轮要原样带回去，provider 才不会拒绝。`raw` 是整块的 JSON 文本。
    Thinking { raw: String },
    /// 工具的结果，放在下一条 user 消息里，`id` 对应 `ToolUse` 的 id。版本冲突也原样放这里（`is_error`）。
    ToolResult { id: String, output: String, is_error: bool },
}
