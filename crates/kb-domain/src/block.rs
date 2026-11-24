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
}
