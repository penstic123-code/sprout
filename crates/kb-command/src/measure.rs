//! 命令层量空间（design/canvas-objects.md「卡多高」）：卡的高跟内容，量字要主题，命令层看不到主题——
//! 软件把量法装进 Engine（`Engine::set_measure`，kb-scene ruler.rs 那把尺子），放卡、找空位、让位、搬进框、长高时顶边不动都经这里量，
//! 同一批里刚建的卡也量得到（量的是那一步的工作快照）。没装量法（测试、还没拿到主题）才按槽估（kb-layout `footprint`）。

use std::{collections::HashMap, ops::Deref, sync::Arc};

use kb_domain::{Change, Id, Instance, Node, Snapshot};
use kb_layout::space::{footprint, Geometry, Spaces};

use crate::settings::SpaceSettings;

/// 为一份快照备一把尺子；还量不了（没拿到主题）回 None。
pub type Measure = Arc<dyn Fn(&Snapshot) -> Option<Card> + Send + Sync>;
/// 一把尺子：这张卡（实例可以还不在快照里，节点得在）此刻多大，局部单位。
pub type Card = Box<dyn Fn(&Instance, &Node) -> [f64; 2]>;

/// 设置里的 `[space]` 加上量卡法：命令层要"东西多大"的地方都拿它，不直接拿设置。
#[derive(Clone, Copy)]
pub struct Geo<'a> {
    pub cfg: &'a SpaceSettings,
    pub measure: Option<&'a Measure>,
}

impl Deref for Geo<'_> {
    type Target = SpaceSettings;
    fn deref(&self) -> &SpaceSettings {
        self.cfg
    }
}

impl Geo<'_> {
    pub fn ruler<'s>(&self, snap: &'s Snapshot) -> Ruler<'s> {
        Ruler { snap, g: self.cfg.geometry(), card: self.measure.and_then(|m| m(snap)) }
    }

    /// 这份快照的空间几何，卡按量好的尺寸占地方。
    pub fn spaces(&self, snap: &Snapshot) -> Spaces {
        self.ruler(snap).spaces()
    }

    /// 一次写入前后每张卡多大（Engine::plan 规划完量一次，grow.rs 和 nest.rs 共用）。没装量法是两张空表，用到的地方按槽估。
    pub fn sizes(&self, snap: &Snapshot, changes: &[Change]) -> Sizes {
        if self.measure.is_none() {
            return Sizes::default();
        }
        let mut after = snap.clone();
        changes.iter().for_each(|c| after.apply(c));
        Sizes { before: self.ruler(snap).all(), after: self.ruler(&after).all() }
    }
}

/// 写入前（规划时看到的快照）和写入后（加上这次的改动）每张卡量出来多大。
#[derive(Default)]
pub struct Sizes {
    pub before: HashMap<Id, [f64; 2]>,
    pub after: HashMap<Id, [f64; 2]>,
}

pub struct Ruler<'s> {
    snap: &'s Snapshot,
    g: Geometry,
    card: Option<Card>,
}

impl Ruler<'_> {
    /// 一张卡多大：量得了就量，量不了按槽估。子白板（框）的大小归几何算，不在这里问。
    pub fn card(&self, inst: &Instance) -> [f64; 2] {
        match (&self.card, self.snap.nodes.get(&inst.node).filter(|n| !kb_domain::board::is_board(n))) {
            (Some(card), Some(node)) => card(inst, node),
            _ => footprint(inst.size, self.g.slot),
        }
    }

    pub fn spaces(&self) -> Spaces {
        Spaces::of_measured(self.snap, self.g, &self.all())
    }

    /// 快照里每张卡量出来多大（量不了是空表）。
    pub fn all(&self) -> HashMap<Id, [f64; 2]> {
        if self.card.is_none() {
            return HashMap::new();
        }
        self.cards().map(|i| (i.id, self.card(i))).collect()
    }

    /// 快照里的卡：不是子白板、也没有子项的实例（有子项的是框，大小归几何）。
    pub fn cards(&self) -> impl Iterator<Item = &Instance> {
        let parents: std::collections::HashSet<_> = self.snap.instances.iter().filter_map(|i| i.parent).collect();
        let board = |i: &Instance| self.snap.nodes.get(&i.node).is_some_and(kb_domain::board::is_board);
        self.snap.instances.iter().filter(move |i| !parents.contains(&i.id) && !board(i))
    }
}
