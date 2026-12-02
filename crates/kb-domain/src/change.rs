//! Change：原子改动，封闭、很少（plan.md 4.1）。撤销、审计、崩溃恢复只在这一层。
//! 每个 Change 同时带着改前和改后，逆操作就是两者对调，所以不会和正向版本不一致。
//! 一次操作（`Operation`）里不要对同一个对象放两条 Change：后一条的"改前"会过期。

use serde::{Deserialize, Serialize};

use crate::{recall::Review, Bend, Component, Id, Instance, Message, Note, Region, Session, Stroke};

#[derive(Clone, PartialEq, Debug, Serialize, Deserialize)]
pub enum Change {
    Note { before: Option<Note>, after: Option<Note> },
    Instance { before: Option<Instance>, after: Option<Instance> },
    Region { before: Option<Region>, after: Option<Region> },
    Session { before: Option<Session>, after: Option<Session> },
    Message { before: Option<Message>, after: Option<Message> },
    Component { before: Option<Component>, after: Option<Component> },
    Stroke { before: Option<Stroke>, after: Option<Stroke> },
    /// 一次闪卡复习（recall.rs）。身份是卡（笔记 id + 卡片 id），不是这条记录的 id：同一张卡后来又复习过，前一次就不能单独撤销（它的状态是后一次的起点）。
    Review { before: Option<Review>, after: Option<Review> },
    /// 一条线的手动弯法（bend.rs）。身份是 `Bend::id()`，由关系的两头和类型算出。
    Bend { before: Option<Bend>, after: Option<Bend> },
}

/// 被改对象的身份：撤销时用它判断后来有没有人动过。第三项只有复习用（笔记里的哪张卡），别的都是空串。
pub type Key = (&'static str, Id, String);

impl Change {
    pub fn inverse(&self) -> Change {
        match self.clone() {
            Change::Note { before, after } => Change::Note { before: after, after: before },
            Change::Instance { before, after } => Change::Instance { before: after, after: before },
            Change::Region { before, after } => Change::Region { before: after, after: before },
            Change::Session { before, after } => Change::Session { before: after, after: before },
            Change::Message { before, after } => Change::Message { before: after, after: before },
            Change::Component { before, after } => Change::Component { before: after, after: before },
            Change::Stroke { before, after } => Change::Stroke { before: after, after: before },
            Change::Review { before, after } => Change::Review { before: after, after: before },
            Change::Bend { before, after } => Change::Bend { before: after, after: before },
        }
    }

    /// 同一对象的两条改动并成一条：第一条的改前、`last` 的改后（批量里同一对象改了几次就并成这一条）。
    /// 两条不是同一种时没有"并"可言，取 `last`。
    pub fn span(&self, last: Change) -> Change {
        match (self.clone(), last) {
            (Change::Note { before, .. }, Change::Note { after, .. }) => Change::Note { before, after },
            (Change::Instance { before, .. }, Change::Instance { after, .. }) => Change::Instance { before, after },
            (Change::Region { before, .. }, Change::Region { after, .. }) => Change::Region { before, after },
            (Change::Session { before, .. }, Change::Session { after, .. }) => Change::Session { before, after },
            (Change::Message { before, .. }, Change::Message { after, .. }) => Change::Message { before, after },
            (Change::Component { before, .. }, Change::Component { after, .. }) => Change::Component { before, after },
            (Change::Stroke { before, .. }, Change::Stroke { after, .. }) => Change::Stroke { before, after },
            (Change::Review { before, .. }, Change::Review { after, .. }) => Change::Review { before, after },
            (Change::Bend { before, .. }, Change::Bend { after, .. }) => Change::Bend { before, after },
            (_, last) => last,
        }
    }

    pub fn key(&self) -> Key {
        match self {
            Change::Note { before, after } => ("note", before.as_ref().or(after.as_ref()).map(|n| n.node.id).expect("改前改后至少有一个"), String::new()),
            Change::Instance { before, after } => ("instance", before.as_ref().or(after.as_ref()).map(|i| i.id).expect("改前改后至少有一个"), String::new()),
            Change::Region { before, after } => ("region", before.as_ref().or(after.as_ref()).map(|r| r.id).expect("改前改后至少有一个"), String::new()),
            Change::Session { before, after } => ("session", before.as_ref().or(after.as_ref()).map(|r| r.id).expect("改前改后至少有一个"), String::new()),
            Change::Message { before, after } => ("message", before.as_ref().or(after.as_ref()).map(|r| r.id).expect("改前改后至少有一个"), String::new()),
            Change::Component { before, after } => ("component", before.as_ref().or(after.as_ref()).map(|r| r.id).expect("改前改后至少有一个"), String::new()),
            Change::Stroke { before, after } => ("stroke", before.as_ref().or(after.as_ref()).map(|r| r.id).expect("改前改后至少有一个"), String::new()),
            Change::Review { before, after } => {
                let r = before.as_ref().or(after.as_ref()).expect("改前改后至少有一个");
                ("review", r.node, r.card.clone())
            }
            Change::Bend { before, after } => ("bend", before.as_ref().or(after.as_ref()).map(Bend::id).expect("改前改后至少有一个"), String::new()),
        }
    }
}

/// 同一个对象的几条改动折成一条（取第一次的改前、最后一次的改后）；改前改后相同（建了又删）的整条去掉。按 Key 查位置，大批量也是线性。
/// batch 合步骤、成组撤销 / 重做合并几次操作都走这里，保持"一次操作每个对象一条"。
pub fn fold_all(changes: Vec<Change>) -> Vec<Change> {
    let mut out: Vec<Change> = Vec::new();
    let mut at: std::collections::HashMap<Key, usize> = std::collections::HashMap::new();
    for ch in changes {
        match at.entry(ch.key()) {
            std::collections::hash_map::Entry::Occupied(e) => out[*e.get()] = out[*e.get()].span(ch),
            std::collections::hash_map::Entry::Vacant(e) => {
                e.insert(out.len());
                out.push(ch);
            }
        }
    }
    out.retain(|c| *c != c.inverse());
    out
}

/// 一组改动的整体逆操作：逆序，每条取逆。
pub fn invert_all(changes: &[Change]) -> Vec<Change> {
    changes.iter().rev().map(Change::inverse).collect()
}
