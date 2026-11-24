//! 快照：某个版本的完整只读状态，画面只读它（plan.md 5.4）。

use std::collections::HashMap;

use crate::{Id, Instance, Node, Region, Relation};

#[derive(Clone, Debug, Default)]
pub struct Snapshot {
    /// 全局序号（plan.md 3.4）。
    pub rev: u64,
    pub nodes: HashMap<Id, Node>,
    pub instances: Vec<Instance>,
    pub regions: HashMap<Id, Region>,
    pub relations: Vec<Relation>,
}
