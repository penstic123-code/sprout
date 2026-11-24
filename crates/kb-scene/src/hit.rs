//! 命中检测：屏幕点落在哪个节点上。按上一帧画出来的位置算，后画的在上面。

use crate::draw::{Point, Rect};

pub fn top(rects: &[(u64, Rect)], p: Point) -> Option<u64> {
    rects.iter().rev().find(|(_, r)| p[0] >= r[0] && p[0] <= r[2] && p[1] >= r[1] && p[1] <= r[3]).map(|(k, _)| *k)
}
