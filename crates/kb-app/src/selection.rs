//! 白板上的选择：选中的卡（或区域）集合，或者选中的一条线，两者互斥。
//! 所有写入都走这里的方法，互斥规则只在这一处：选线就清卡，选卡就清线。
//! 浮条、菜单、聊天的"选中"副本都从它每帧读，不另存。

use std::collections::HashSet;

use kb_domain::Id;
use kb_scene::edge_hit::EdgeKey;

#[derive(Default)]
pub struct Selection {
    cards: HashSet<Id>,
    edge: Option<EdgeKey>,
}

impl Selection {
    pub fn cards(&self) -> &HashSet<Id> {
        &self.cards
    }

    pub fn edge(&self) -> Option<&EdgeKey> {
        self.edge.as_ref()
    }

    pub fn is_empty(&self) -> bool {
        self.cards.is_empty() && self.edge.is_none()
    }

    pub fn contains(&self, id: &Id) -> bool {
        self.cards.contains(id)
    }

    /// 恰好选中一张时给出它。
    pub fn single(&self) -> Option<Id> {
        let mut it = self.cards.iter();
        match (it.next(), it.next()) {
            (Some(&id), None) => Some(id),
            _ => None,
        }
    }

    pub fn clear(&mut self) {
        self.cards.clear();
        self.edge = None;
    }

    /// 只选这些卡。
    pub fn set(&mut self, ids: impl IntoIterator<Item = Id>) {
        self.clear();
        self.cards.extend(ids);
    }

    /// Shift 单击：没选就加，选了就去掉。
    pub fn toggle(&mut self, id: Id) {
        self.edge = None;
        if !self.cards.remove(&id) {
            self.cards.insert(id);
        }
    }

    pub fn set_edge(&mut self, key: EdgeKey) {
        self.cards.clear();
        self.edge = Some(key);
    }

    /// 取走选中的线（删线、改线时用）。
    pub fn take_edge(&mut self) -> Option<EdgeKey> {
        self.edge.take()
    }
}
