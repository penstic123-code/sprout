//! 关系白板组件的数据和纯规则（roadmap P6 包 ②）：AI 讲几个概念之间的联系时用的一小块结构化白板。
//! 存在 Component::data 里（kind = "relation_board"）。画法在 kb-scene components/relation_board.rs，
//! 命令在 kb-command update_relation_board.rs。

use serde::{Deserialize, Serialize};

use crate::Id;

pub const KIND: &str = "relation_board";

/// 可选的布局名，和 kb-layout 的注册表一一对应（kb-scene 的测试保证每个都存在）。第一个是默认。
pub const LAYOUTS: [&str; 2] = ["force", "radial"];

/// 一个节点：引用一张已有的卡（card），或者只是一个短标签。
/// label 总是写进来：画的时候不查快照；引用的卡之后改名，这里不跟（下次更新时可以重给）。
#[derive(Clone, PartialEq, Debug, Serialize, Deserialize)]
pub struct Item {
    /// 组件内部的短名（n1、n2……），关系用它连接，命令返回给调用方。
    pub key: String,
    pub label: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub card: Option<Id>,
}

/// 一条带类型的关系。kind 是关系类型名，样式取主题 `[edge.<名>]`，没有就用 `[edge.semantic]`。
#[derive(Clone, PartialEq, Debug, Serialize, Deserialize)]
pub struct Link {
    pub from: String,
    pub to: String,
    pub kind: String,
}

#[derive(Clone, PartialEq, Debug, Serialize, Deserialize)]
pub struct RelationBoard {
    pub title: String,
    pub layout: String,
    #[serde(default)]
    pub nodes: Vec<Item>,
    #[serde(default)]
    pub links: Vec<Link>,
}

impl RelationBoard {
    /// 按短名或标签找节点（短名优先）。
    pub fn find(&self, name: &str) -> Option<&Item> {
        self.nodes.iter().find(|n| n.key == name).or_else(|| self.nodes.iter().find(|n| n.label == name))
    }

    /// 下一个没用过的短名。
    pub fn next_key(&self) -> String {
        (self.nodes.len() + 1..).map(|i| format!("n{i}")).find(|k| self.nodes.iter().all(|n| &n.key != k)).expect("无穷迭代器")
    }

    /// AI 每轮读的概要：节点（短名 + 标签）和关系，AI 才知道往哪里加。
    pub fn summary(&self) -> String {
        let nodes: Vec<String> = self.nodes.iter().map(|n| format!("{} {}", n.key, n.label)).collect();
        let links: Vec<String> = self.links.iter().map(|l| format!("{} -{}-> {}", l.from, l.kind, l.to)).collect();
        format!("「{}」{}；节点：{}；关系：{}", self.title, self.layout, nodes.join("、"), if links.is_empty() { "无".into() } else { links.join("、") })
    }
}
