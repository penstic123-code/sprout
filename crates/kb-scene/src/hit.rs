//! 命中检测：屏幕点、屏幕框落在哪些节点上。按上一帧画出来的矩形查，重叠时后画的在上面（排在后面的赢）。
//! 不建空间索引，逐个扫：每帧只问几次（悬停、点击、选区框），远看一屏几千张卡扫一遍也只要几微秒；
//! 每帧重建 R 树却按卡数付毫秒级（远看平铺一万张、六千张在屏上时约 1.9 ms，比编码图元还贵）。

use std::collections::HashSet;

use kb_domain::Id;

use crate::draw::{Point, Rect, union};

#[derive(Default)]
pub struct Index {
    /// 按绘制顺序，最后一个在最上面。
    rects: Vec<(Id, Rect)>,
}

impl Index {
    /// rects 按绘制顺序，最后一个在最上面。
    pub fn new(rects: Vec<(Id, Rect)>) -> Self {
        Self { rects }
    }

    pub fn top(&self, p: Point) -> Option<Id> {
        self.rects.iter().rev().find(|(_, r)| p[0] >= r[0] && p[0] <= r[2] && p[1] >= r[1] && p[1] <= r[3]).map(|&(id, _)| id)
    }

    /// 和屏幕框 r 有重叠的所有节点。
    pub fn within(&self, r: Rect) -> Vec<Id> {
        let r = [r[0].min(r[2]), r[1].min(r[3]), r[0].max(r[2]), r[1].max(r[3])];
        self.rects.iter().filter(|(_, e)| e[0] <= r[2] && e[2] >= r[0] && e[1] <= r[3] && e[3] >= r[1]).map(|&(id, _)| id).collect()
    }

    /// ids 里画出来的那些节点合起来占的屏幕框（同一个 id 画了几处就合起来）；一个都没画（都在视野外）就是 None。
    pub fn bounds(&self, ids: &HashSet<Id>) -> Option<Rect> {
        if ids.is_empty() {
            return None;
        }
        self.rects.iter().filter(|(id, _)| ids.contains(id)).map(|&(_, r)| r).reduce(union)
    }
}
