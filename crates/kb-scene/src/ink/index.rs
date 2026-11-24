//! 笔迹的空间索引：每条笔迹切成线段放进 R 树（世界坐标）。橡皮擦问"这附近有哪几条"，
//! 画面问"视野里有哪几条"，都不用扫全部笔迹。

use kb_domain::Id;
use rstar::{AABB, RTree, RTreeObject};

use crate::ink::fit::seg_dist;

struct Seg {
    id: Id,
    a: [f64; 3],
    b: [f64; 3],
}

impl RTreeObject for Seg {
    type Envelope = AABB<[f64; 2]>;
    fn envelope(&self) -> Self::Envelope {
        AABB::from_corners([self.a[0], self.a[1]], [self.b[0], self.b[1]])
    }
}

#[derive(Default)]
pub struct Index {
    tree: RTree<Seg>,
}

impl Index {
    pub fn new<'a>(strokes: impl Iterator<Item = (Id, &'a [[f64; 3]])>) -> Index {
        let segs = strokes.flat_map(|(id, ps)| ps.windows(2).map(move |w| Seg { id, a: w[0], b: w[1] })).collect();
        Index { tree: RTree::bulk_load(segs) }
    }

    /// 离 p 不超过 r 的笔迹。
    pub fn near(&self, p: [f64; 2], r: f64) -> Vec<Id> {
        let env = AABB::from_corners([p[0] - r, p[1] - r], [p[0] + r, p[1] + r]);
        let mut ids: Vec<Id> = self.tree.locate_in_envelope_intersecting(env).filter(|s| seg_dist([p[0], p[1], 0.0], s.a, s.b) <= r).map(|s| s.id).collect();
        ids.sort();
        ids.dedup();
        ids
    }

    /// 和矩形 [x0, y0, x1, y1] 有交的笔迹。
    pub fn within(&self, r: [f64; 4]) -> Vec<Id> {
        let env = AABB::from_corners([r[0], r[1]], [r[2], r[3]]);
        let mut ids: Vec<Id> = self.tree.locate_in_envelope_intersecting(env).map(|s| s.id).collect();
        ids.sort();
        ids.dedup();
        ids
    }
}
