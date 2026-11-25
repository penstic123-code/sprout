//! 视口裁剪（roadmap P8 包 ①）：每个实例的目标样式（不含悬停、选中和过渡）、连线端点归哪个实例、世界坐标的 R 树、
//! 要画的连线（两头的实例和样式），
//! 按（主题版本、快照版本、级别、地图上层、聚焦）缓存，这几样不变时每帧不再逐个合并样式、查表。
//! 一万个实例时，每帧只有屏幕附近的（和选中、拖动、悬停的）走完整路径（过渡、出图元）；
//! 屏外的只用缓存的样式算中心和矩形，给连线端点和地名位置用。只是数据，不画东西。

use std::collections::HashMap;

use kb_domain::{Id, Snapshot};
use kb_theme::{EdgeStyle, NodeStyle, Theme};
use rstar::{AABB, RTree, primitives::GeomWithData};

use crate::edge::End;

/// 一个实例缓存下来的东西。和快照里的实例同序。
pub struct Base {
    /// 在 `snap.instances` 里的下标。
    pub inst: usize,
    pub node: Id,
    /// 目标样式在 `styles` 里的下标（相同的样式只存一份）。
    pub look: u32,
}

/// 一条可能要画的连线：两头都有端点、都没压成淡点、主题里有样式。每帧只按端点位置判断在不在屏幕上。
pub struct Edge {
    /// 在 `snap.relations` 里的下标。
    pub rel: usize,
    /// 两头端点在 `base` 里的下标。
    pub a: usize,
    pub b: usize,
    pub style: EdgeStyle,
}

pub type Key = (u64, u64, kb_theme::Lod, usize, Option<u64>);

#[derive(Default)]
pub struct Cull {
    key: Option<Key>,
    pub base: Vec<Base>,
    pub styles: Vec<NodeStyle>,
    /// 节点 → 连线端点用它的哪个实例（`base` 下标）：平时是第一个，聚焦时是这一圈里的；淡出的不当端点。
    pub owner: HashMap<Id, usize>,
    /// 实例 id → `base` 下标（选中、拖动、悬停的按 id 找）。
    pub at: HashMap<Id, usize>,
    pub edges: Vec<Edge>,
    tree: RTree<GeomWithData<[f64; 2], usize>>,
}

impl Cull {
    pub fn fresh(&self, key: Key) -> bool {
        self.key == Some(key)
    }

    /// 重建。entries：（实例下标、世界坐标、实例 id、节点、样式的号、目标样式、淡出）。
    /// 样式的号从 0 起按出现先后编（board.rs 的样式缓存），同号同样式。
    pub fn rebuild(&mut self, key: Key, entries: impl Iterator<Item = (usize, [f64; 2], Id, Id, u32, NodeStyle, bool)>, focusing: bool) {
        self.key = Some(key);
        self.base.clear();
        self.styles.clear();
        self.owner.clear();
        self.at.clear();
        let mut points = Vec::new();
        for (inst, pos, id, node, look, style, faded) in entries {
            let i = self.base.len();
            if look as usize == self.styles.len() {
                self.styles.push(style);
            }
            self.base.push(Base { inst, node, look });
            self.at.insert(id, i);
            points.push(GeomWithData::new(pos, i));
            // 和画的时候同一条规则：聚焦时这一圈的（后来的盖前面的），平时第一个。
            if focusing {
                if !faded {
                    self.owner.insert(node, i);
                }
            } else {
                self.owner.entry(node).or_insert(i);
            }
        }
        self.tree = RTree::bulk_load(points);
    }

    /// 重建要画的连线（在 `rebuild` 之后调用，用它定下的端点）。deep：节点压成了淡点（不连线）。
    pub fn rebuild_edges(&mut self, snap: &Snapshot, theme: &Theme, deep: impl Fn(Id) -> bool) {
        self.edges.clear();
        // 被拒绝的关系只是记忆，不画；压成淡点的节点不连线：地图缩小时只剩上面几层的线，不出聚合粗线。
        for (rel, r) in snap.relations.iter().enumerate().filter(|(_, r)| r.live() && !deep(r.from) && !deep(r.to)) {
            let sub = match &r.kind {
                kb_domain::RelationKind::Semantic(t) => Some(t.as_str()),
                _ => None,
            };
            let (Some(&a), Some(&b), Some(style)) = (self.owner.get(&r.from), self.owner.get(&r.to), theme.edge.styled(r.kind.theme_key(), sub, r.status.word())) else {
                continue;
            };
            self.edges.push(Edge { rel, a, b, style });
        }
    }

    /// 世界坐标框里的实例（`base` 下标）。
    pub fn within(&self, lo: [f64; 2], hi: [f64; 2]) -> impl Iterator<Item = usize> + '_ {
        self.tree.locate_in_envelope(AABB::from_corners(lo, hi)).map(|p| p.data)
    }
}

/// 连线端点和地名位置查的表：节点 → 它的端点。
pub struct Ends<'a> {
    pub owner: &'a HashMap<Id, usize>,
    pub at: &'a [End],
}

impl Ends<'_> {
    pub fn get(&self, node: &Id) -> Option<&End> {
        self.owner.get(node).map(|&i| &self.at[i])
    }
}
