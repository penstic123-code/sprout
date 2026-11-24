//! 会话和消息（chat-ai.md）。消息是有序内容块；会话、消息和命令改的卡片一样走 Change 和操作日志。

use serde::{Deserialize, Serialize};

use crate::{Block, Id};

#[derive(Clone, Copy, PartialEq, Eq, Debug, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Role {
    User,
    Assistant,
}

#[derive(Clone, PartialEq, Debug, Serialize, Deserialize)]
pub struct Session {
    pub id: Id,
    pub title: String,
}

#[derive(Clone, PartialEq, Debug, Serialize, Deserialize)]
pub struct Message {
    pub id: Id,
    pub session: Id,
    /// 会话内的顺序，从 1 起。
    pub seq: u64,
    pub role: Role,
    pub blocks: Vec<Block>,
}
