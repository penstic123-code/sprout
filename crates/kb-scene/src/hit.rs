//! 命中检测：屏幕点、屏幕框落在哪些节点上。按上一帧画出来的矩形建 R 树，
//! 重叠时后画的在上面（绘制顺序号大的赢）。

use std::collections::{HashMap, HashSet};

use kb_domain::Id;
use rstar::{AABB, RTree, RTreeObject};

use crate::draw::{Point, Rect};

struct Entry {
    id: Id,
    /// 绘制顺序，越大越靠上。
    order: usize,
    rect: Rect,
}

impl RTreeObject for Entry {
    type Envelope = AABB<[f32; 2]>;

    fn envelope(&self) -> Self::Envelope {
        AABB::from_corners([self.rect[0], self.rect[1]], [self.rect[2], self.rect[3]])
    }
}

#[derive(Default)]
pub struct Index {
    tree: RTree<Entry>,
    /// 按 id 查画出来的框（同一个 id 画了几处就合起来）：`bounds` 只查选中的几张，不扫整棵树。
    by_id: HashMap<Id, Rect>,
}

impl Index {
    /// rects 按绘制顺序，最后一个在最上面。
    pub fn new(rects: &[(Id, Rect)]) -> Self {
        let entries = rects.iter().enumerate().map(|(order, &(id, rect))| Entry { id, order, rect }).collect();
        let mut by_id = HashMap::with_capacity(rects.len());
        for &(id, r) in rects {
            by_id.entry(id).and_modify(|a| *a = union(*a, r)).or_insert(r);
        }
        Self { tree: RTree::bulk_load(entries), by_id }
    }

    pub fn top(&self, p: Point) -> Option<Id> {
        self.tree.locate_in_envelope_intersecting(AABB::from_point(p)).max_by_key(|e| e.order).map(|e| e.id)
    }

    /// 和屏幕框 r 有重叠的所有节点。
    pub fn within(&self, r: Rect) -> Vec<Id> {
        let env = AABB::from_corners([r[0].min(r[2]), r[1].min(r[3])], [r[0].max(r[2]), r[1].max(r[3])]);
        self.tree.locate_in_envelope_intersecting(env).map(|e| e.id).collect()
    }

    /// ids 里画出来的那些节点合起来占的屏幕框；一个都没画（都在视野外）就是 None。
    pub fn bounds(&self, ids: &HashSet<Id>) -> Option<Rect> {
        ids.iter().filter_map(|id| self.by_id.get(id).copied()).reduce(union)
    }
}

fn union(a: Rect, b: Rect) -> Rect {
    [a[0].min(b[0]), a[1].min(b[1]), a[2].max(b[2]), a[3].max(b[3])]
}
