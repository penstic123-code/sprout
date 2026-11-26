//! 命中检测：屏幕点、屏幕框落在哪些节点上。按上一帧画出来的矩形查，重叠时后画的在上面（排在后面的赢）。
//! 不建空间索引，逐个扫：每帧只问几次（悬停、点击、选区框），远看一屏几千张卡扫一遍也只要几微秒；
//! 每帧重建 R 树却按卡数付毫秒级（远看平铺一万张、六千张在屏上时约 1.9 ms，比编码图元还贵）。
//!
//! 展开的区域（ui-redesign.md「白板编辑规矩」）：身子是空白——点、拖都当空白处（平移、框选），只有区域名点得到（`name_at`）；
//! 身子的矩形还留着，拖进区域（`within`）、框选整块框进来（`pick`）要用。

use std::collections::HashSet;

use kb_domain::Id;

use crate::draw::{Point, Rect, union};

#[derive(Default)]
pub struct Index {
    /// 按绘制顺序，最后一个在最上面。
    rects: Vec<(Id, Rect)>,
    /// 展开的区域的名字（区域 id、名字那一行的屏幕矩形）：有名字的 id 在 rects 里的那一项是区域的身子。
    names: Vec<(Id, Rect)>,
}

pub(crate) fn inside(p: Point, r: &Rect) -> bool {
    p[0] >= r[0] && p[0] <= r[2] && p[1] >= r[1] && p[1] <= r[3]
}

fn norm(r: Rect) -> Rect {
    [r[0].min(r[2]), r[1].min(r[3]), r[0].max(r[2]), r[1].max(r[3])]
}

impl Index {
    /// rects 按绘制顺序，最后一个在最上面；raised（选中的卡）画在最上层，命中顺序也挪到最后（彼此先后不变）。
    pub fn new(mut rects: Vec<(Id, Rect)>, names: Vec<(Id, Rect)>, raised: &HashSet<Id>) -> Self {
        if !raised.is_empty() {
            let up: Vec<(Id, Rect)> = rects.iter().filter(|(id, _)| raised.contains(id)).copied().collect();
            if !up.is_empty() {
                rects.retain(|(id, _)| !raised.contains(id));
                rects.extend(up);
            }
        }
        Self { rects, names }
    }

    /// 是不是一块展开的区域（屏上一般只有几块，逐个比）。
    pub fn is_region(&self, id: Id) -> bool {
        self.names.iter().any(|(n, _)| *n == id)
    }

    /// 点在哪张卡（收起的区域、文件夹也算卡）上；展开的区域的身子不算（那是空白处）。
    pub fn top(&self, p: Point) -> Option<Id> {
        self.rects.iter().rev().find(|(id, r)| inside(p, r) && !self.is_region(*id)).map(|&(id, _)| id)
    }

    /// 点在哪块展开的区域的名字上。
    pub fn name_at(&self, p: Point) -> Option<Id> {
        self.names.iter().rev().find(|(_, r)| inside(p, r)).map(|&(id, _)| id)
    }

    /// 点落在哪块展开的区域的身子里（区域套区域取最里面那块：里面的后画）。白板工具条上方那行"区域名 · n 张"用。
    pub fn region_at(&self, p: Point) -> Option<Id> {
        self.rects.iter().rev().find(|(id, r)| inside(p, r) && self.is_region(*id)).map(|&(id, _)| id)
    }

    /// 和屏幕框 r 有重叠的所有节点（展开的区域按身子算）。
    pub fn within(&self, r: Rect) -> Vec<Id> {
        let r = norm(r);
        self.rects.iter().filter(|(_, e)| e[0] <= r[2] && e[2] >= r[0] && e[1] <= r[3] && e[3] >= r[1]).map(|&(id, _)| id).collect()
    }

    /// 框选：卡碰到就选，展开的区域要整块框进来。
    pub fn pick(&self, r: Rect) -> impl Iterator<Item = Id> + '_ {
        let r = norm(r);
        self.rects
            .iter()
            .filter(move |(id, e)| match self.is_region(*id) {
                true => e[0] >= r[0] && e[2] <= r[2] && e[1] >= r[1] && e[3] <= r[3],
                false => e[0] <= r[2] && e[2] >= r[0] && e[1] <= r[3] && e[3] >= r[1],
            })
            .map(|&(id, _)| id)
    }

    /// 画出来的卡（不含展开的区域）：只拖一张卡时吸它们的边和中线（snap.rs）。
    pub fn cards(&self) -> impl Iterator<Item = (Id, Rect)> + '_ {
        self.rects.iter().filter(|(id, _)| !self.is_region(*id)).copied()
    }

    /// 一个节点画在哪（同一个 id 画了几处取最上面那处）。
    pub fn rect(&self, id: Id) -> Option<Rect> {
        self.rects.iter().rev().find(|(i, _)| *i == id).map(|&(_, r)| r)
    }

    /// ids 里画出来的那些节点合起来占的屏幕框（同一个 id 画了几处就合起来）；一个都没画（都在视野外）就是 None。
    pub fn bounds(&self, ids: &HashSet<Id>) -> Option<Rect> {
        if ids.is_empty() {
            return None;
        }
        self.rects.iter().filter(|(id, _)| ids.contains(id)).map(|&(_, r)| r).reduce(union)
    }
}
