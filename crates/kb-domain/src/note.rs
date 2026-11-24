//! 笔记：一个 Markdown 文件的完整内容（plan.md 3.2）。
//! `Node` 是画面用的部分；frontmatter 里的语义关系和包含也属于这个文件，所以一起放这里。
//! 文件写入和 `Change` 都以整篇笔记为单位。

use serde::{Deserialize, Serialize};

use crate::{Node, Relation};

#[derive(Clone, PartialEq, Debug, Serialize, Deserialize)]
pub struct Note {
    pub node: Node,
    /// 从这篇笔记出发的 Semantic 和 Contains 关系（`from` 都是本节点）。
    /// 规范顺序：Semantic 在前，Contains 在后；写文件和读文件都按这个顺序。
    pub relations: Vec<Relation>,
}
