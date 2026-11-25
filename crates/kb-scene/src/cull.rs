//! 视口裁剪（roadmap P8 包 ①）：每个实例的目标样式（不含悬停、选中和过渡）、连线端点归哪个实例、世界坐标的 R 树、
//! 要画的连线（两头的实例和样式），和只随快照、主题变的派生数据（basis.rs）。
//! 是（快照、主题、级别、地图上层、聚焦）的纯函数：`Job::run` 不碰白板，界面在后台线程上跑它（architecture.md 第 3 节），
//! 做好之前白板照旧画上一份缓存和它的快照——一万节点重建要几十毫秒，不能落在任何一帧里。
//! 每帧只有屏幕附近的（和选中、拖动、悬停的）走完整路径（过渡、出图元）；
//! 屏外的只用缓存的样式算中心和矩形，给连线端点和地名位置用。只是数据，不画东西。

use std::{
    collections::{HashMap, HashSet},
    sync::Arc,
};

use kb_domain::{Id, RelationKind, Snapshot};
use kb_theme::{EdgeStyle, Lod, NodeStyle, Theme};
use rstar::{AABB, RTree, primitives::GeomWithData};

use crate::{
    basis::Basis,
    edge::End,
    looks::{Looks, look},
    map,
};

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

/// （主题版本、快照版本、级别、地图上层、聚焦的指纹）。
pub type Key = (u64, u64, Lod, usize, Option<u64>);

pub struct Cull {
    pub key: Key,
    /// 缓存是按这份快照建的：下标都指向它，白板画的也是它。
    pub snap: Arc<Snapshot>,
    pub basis: Arc<Basis>,
    pub base: Vec<Base>,
    pub styles: Vec<NodeStyle>,
    /// 节点 → 连线端点用它的哪个实例（`base` 下标）：平时是第一个，聚焦时是这一圈里的；淡出的不当端点。
    pub owner: HashMap<Id, usize>,
    /// 实例 id → `base` 下标（选中、拖动、悬停的按 id 找）。
    pub at: HashMap<Id, usize>,
    pub edges: Vec<Edge>,
    tree: RTree<GeomWithData<[f64; 2], usize>>,
}

/// 一次重建要的全部输入（都是拥有的，能送到别的线程）。
pub struct Job {
    pub key: Key,
    pub snap: Arc<Snapshot>,
    pub theme: Arc<Theme>,
    /// 聚焦的这一圈（实例 id）。
    pub focus: Option<HashSet<Id>>,
    /// 上一份的派生数据：（主题版本、快照版本）没变就沿用。
    pub basis: Option<Arc<Basis>>,
}

impl Job {
    pub fn run(self) -> Cull {
        let Job { key, snap, theme, focus, basis } = self;
        let (_, _, level, upper, _) = key;
        let basis = basis.filter(|b| b.key == (theme.version, snap.rev)).unwrap_or_else(|| Arc::new(Basis::new(&snap, &theme)));
        let focusing = focus.is_some();
        let levels = theme.map.levels as usize;
        let deep = |node: Id| !map::visible(&basis.tree, node, upper, levels, focusing);
        let mut looks = Looks::new();
        let (mut base, mut styles, mut owner, mut at) = (Vec::with_capacity(snap.instances.len()), Vec::new(), HashMap::new(), HashMap::new());
        let mut points = Vec::with_capacity(snap.instances.len());
        for (inst_i, inst) in snap.instances.iter().enumerate() {
            let Some(node) = snap.nodes.get(&inst.node) else { continue };
            let faded = focus.as_ref().is_some_and(|f| !f.contains(&inst.id));
            let (style, _, look_i) = look(&mut looks, &theme, level, &basis, inst, node, [false, false, deep(node.id), faded]);
            let i = base.len();
            // 样式的号从 0 起按出现先后编，同号同样式：新号就是下一个。
            if look_i as usize == styles.len() {
                styles.push(style);
            }
            base.push(Base { inst: inst_i, node: node.id, look: look_i });
            at.insert(inst.id, i);
            points.push(GeomWithData::new(inst.pos, i));
            // 和画的时候同一条规则：聚焦时这一圈的（后来的盖前面的），平时第一个。
            if focusing {
                if !faded {
                    owner.insert(node.id, i);
                }
            } else {
                owner.entry(node.id).or_insert(i);
            }
        }
        // 被拒绝的关系只是记忆，不画；压成淡点的节点不连线：地图缩小时只剩上面几层的线，不出聚合粗线。
        let mut edges = Vec::new();
        for (rel, r) in snap.relations.iter().enumerate().filter(|(_, r)| r.live() && !deep(r.from) && !deep(r.to)) {
            let sub = match &r.kind {
                RelationKind::Semantic(t) => Some(t.as_str()),
                _ => None,
            };
            let (Some(&a), Some(&b), Some(style)) = (owner.get(&r.from), owner.get(&r.to), theme.edge.styled(r.kind.theme_key(), sub, r.status.word())) else {
                continue;
            };
            edges.push(Edge { rel, a, b, style });
        }
        drop(looks);
        Cull { key, snap, basis, base, styles, owner, at, edges, tree: RTree::bulk_load(points) }
    }
}

impl Cull {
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
