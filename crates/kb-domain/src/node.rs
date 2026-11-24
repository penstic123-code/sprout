//! 节点：一篇 Markdown 笔记在内存里的样子（plan.md 3.2）。

use serde::{Deserialize, Serialize};

use crate::Id;

#[derive(Clone, Copy, PartialEq, Eq, Debug, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Status {
    #[default]
    Draft,
    Confirmed,
}

#[derive(Clone, PartialEq, Debug, Serialize, Deserialize)]
pub struct Node {
    pub id: Id,
    /// 节点类型（note、task……）。主题按它找 `[kind.<kind>]` 的外观。
    pub kind: String,
    pub status: Status,
    pub title: String,
    pub body: String,
}
