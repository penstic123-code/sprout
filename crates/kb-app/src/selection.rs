//! 白板上的选择：选中的卡（或区域）集合，或者选中的一条线，两者互斥；套索还能连笔迹一起圈（笔迹只跟着卡选、不单独留：换了选择就清）。
//! 所有写入都走这里的方法，互斥规则只在这一处：选线就清卡，选卡就清线，只有套索 `set_lasso` 能带上笔迹。
//! 浮条、菜单、聊天的"选中"副本都从它每帧读，不另存。

use std::collections::HashSet;

use kb_domain::Id;
use kb_scene::edge_hit::EdgeKey;

#[derive(Default)]
pub struct Selection {
    cards: HashSet<Id>,
    edge: Option<EdgeKey>,
    /// 套索圈中的笔迹（存为图片用，kb-app `stroke_bar.rs`）。
    strokes: HashSet<Id>,
}

impl Selection {
    pub fn cards(&self) -> &HashSet<Id> {
        &self.cards
    }

    pub fn edge(&self) -> Option<&EdgeKey> {
        self.edge.as_ref()
    }

    pub fn strokes(&self) -> &HashSet<Id> {
        &self.strokes
    }

    pub fn is_empty(&self) -> bool {
        self.cards.is_empty() && self.edge.is_none() && self.strokes.is_empty()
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
        self.strokes.clear();
    }

    /// 套索：圈中的卡和笔迹。
    pub fn set_lasso(&mut self, cards: impl IntoIterator<Item = Id>, strokes: impl IntoIterator<Item = Id>) {
        self.set(cards);
        self.strokes.extend(strokes);
    }

    /// 只选这些卡。
    pub fn set(&mut self, ids: impl IntoIterator<Item = Id>) {
        self.clear();
        self.cards.extend(ids);
    }

    /// Shift 单击：没选就加，选了就去掉。
    pub fn toggle(&mut self, id: Id) {
        self.edge = None;
        self.strokes.clear();
        if !self.cards.remove(&id) {
            self.cards.insert(id);
        }
    }

    pub fn set_edge(&mut self, key: EdgeKey) {
        self.cards.clear();
        self.strokes.clear();
        self.edge = Some(key);
    }

    /// 取走选中的线（删线、改线时用）。
    pub fn take_edge(&mut self) -> Option<EdgeKey> {
        self.edge.take()
    }
}
