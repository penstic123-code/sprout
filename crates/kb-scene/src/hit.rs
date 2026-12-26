//! 命中检测：屏幕点、屏幕框落在哪些节点上。按上一帧画出来的矩形查，重叠时后画的在上面（排在后面的赢）。
//! 不建空间索引，逐个扫：每帧只问几次（悬停、点击、选区框），远看一屏几千张卡扫一遍也只要几微秒；
//! 每帧重建 R 树却按卡数付毫秒级（远看平铺一万张、六千张在屏上时约 1.9 ms，比编码图元还贵）。
//!
//! 展开的区域（ui-redesign.md「白板编辑规矩」）：外面那一层和框里的卡同时看得见、都能点——单击区域名（`name_at`）或框身空处
//! （`region_at`，排在卡和线后面）都是选中这块框，选中后再拖它就移框，和收起的框一样。`top` 只答卡（收起的框也算卡）：
//! 悬停、连接点、线的把手、双击建卡要的都是"卡还是不是卡"，框身空处对它们仍是空白。
//! 身子的矩形另有两用：拖进区域（`within`）、框选整块框进来（`pick`）。

use std::collections::HashSet;

use kb_domain::Id;

use crate::order::{Layer, order};
use crate::draw::{Point, Rect, contains, norm, overlaps, union};

#[derive(Default)]
pub struct Index {
    /// 按绘制顺序，最后一个在最上面。
    rects: Vec<(Id, Rect)>,
    /// 和 rects 一一对应：这张卡在卡的 (z, id) 序里排第几（展开的框身填 0，不用）；选中的、悬停的卡抬到最上，填 `usize::MAX`。
    seq: Vec<usize>,
    /// 这一帧画出来的组件：（组件 id，屏幕矩形，画它时已经画了几张卡）。组件盖在序号 ≥ 这个数的卡之下、压在更小的卡之上，点中的顺序跟着画的顺序（R5）。
    covers: Vec<(Id, Rect, usize)>,
    /// 展开的区域的名字（区域 id、名字那一行的屏幕矩形）：有名字的 id 在 rects 里的那一项是区域的身子。
    names: Vec<(Id, Rect)>,
}

impl Index {
    /// rects 按绘制顺序，最后一个在最上面；raised（选中的卡）画在最上层，命中顺序也挪到最后（彼此先后不变）。
    /// 展开的区域选中了也不抬：框身不画到上层，抬了它会盖住里面套着的框，点里面那块的框身空处就选成外面这块。
    /// `seq` 和 rects 一一对应（见字段）。
    pub fn new(mut rects: Vec<(Id, Rect)>, mut seq: Vec<usize>, names: Vec<(Id, Rect)>, hovered: Option<Id>, selected: &HashSet<Id>, covers: Vec<(Id, Rect, usize)>) -> Self {
        // 抬到最上的是 order() 排进 Top 层的卡：和画的是同一条规则，所以画在上面的就是点得到的。
        let lift = |id: &Id| order(Some(*id) == hovered, selected.contains(id), false) == Layer::Top && !names.iter().any(|(n, _)| n == id);
        if (hovered.is_some() || !selected.is_empty()) && rects.iter().any(|(id, _)| lift(id)) {
            let (up, down): (Vec<usize>, Vec<usize>) = (0..rects.len()).partition(|&k| lift(&rects[k].0));
            let ranked: Vec<usize> = down.into_iter().chain(up.iter().copied()).collect();
            let top: HashSet<usize> = up.into_iter().collect();
            seq = ranked.iter().map(|&k| if top.contains(&k) { usize::MAX } else { seq[k] }).collect();
            rects = ranked.iter().map(|&k| rects[k]).collect();
        }
        Self { rects, seq, names, covers }
    }

    /// p 落在序号 ≥ rank 的卡上：组件是在 rank 张卡之后画的，这些卡压在它上面，p 处的组件就点不到。
    pub fn above(&self, rank: usize, p: Point) -> bool {
        self.rects.iter().zip(&self.seq).any(|((id, r), &s)| s >= rank && contains(*r, p) && !self.is_region(*id))
    }

    /// 是不是一块展开的区域（屏上一般只有几块，逐个比）。
    pub fn is_region(&self, id: Id) -> bool {
        self.names.iter().any(|(n, _)| *n == id)
    }

    /// 点在哪张卡（收起的区域、文件夹也算卡）上；展开的区域的身子不算（那是空白处）。
    /// 最上面那张卡在这一点上若被更晚画的组件盖住，就没有卡（点到的是组件，去问组件的落点）。
    pub fn top(&self, p: Point) -> Option<Id> {
        let (k, &(id, _)) = self.rects.iter().enumerate().rev().find(|(_, (id, r))| contains(*r, p) && !self.is_region(*id))?;
        let sunk = self.covers.iter().any(|&(_, r, rank)| rank > self.seq[k] && contains(r, p));
        (!sunk).then_some(id)
    }

    /// 点在哪个组件的身上（没被更晚画的卡盖住；重叠取最后画的）。组件不是卡：它可以被选中、拖动，但没有手柄和浮条。
    pub fn comp_at(&self, p: Point) -> Option<Id> {
        let &(id, _, rank) = self.covers.iter().rev().find(|&&(_, r, _)| contains(r, p))?;
        (!self.above(rank, p)).then_some(id)
    }

    /// 展开的区域 id 的名字块（屏幕矩形）：改名输入框盖在它上面。
    pub fn name_rect(&self, id: Id) -> Option<Rect> {
        self.names.iter().find(|(n, _)| *n == id).map(|&(_, r)| r)
    }

    /// 点在哪块展开的区域的名字上。
    pub fn name_at(&self, p: Point) -> Option<Id> {
        self.names.iter().rev().find(|(_, r)| contains(*r, p)).map(|&(id, _)| id)
    }

    /// 点落在哪块展开的区域的身子里（区域套区域取最里面那块：里面的后画）。白板工具条上方那行"区域名 · n 张"用。
    pub fn region_at(&self, p: Point) -> Option<Id> {
        self.rects.iter().rev().find(|(id, r)| contains(*r, p) && self.is_region(*id)).map(|&(id, _)| id)
    }

    /// 和屏幕框 r 有重叠的所有节点（展开的区域按身子算）。
    pub fn within(&self, r: Rect) -> Vec<Id> {
        let r = norm(r);
        self.rects.iter().filter(|(_, e)| overlaps(*e, r, 0.0)).map(|&(id, _)| id).collect()
    }

    /// 框选：卡碰到就选，展开的区域要整块框进来。
    pub fn pick(&self, r: Rect) -> impl Iterator<Item = Id> + '_ {
        let r = norm(r);
        self.rects
            .iter()
            .filter(move |(id, e)| match self.is_region(*id) {
                true => e[0] >= r[0] && e[2] <= r[2] && e[1] >= r[1] && e[3] <= r[3],
                false => overlaps(*e, r, 0.0),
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
        let comps = self.covers.iter().filter(|(id, ..)| ids.contains(id)).map(|&(_, r, _)| r);
        self.rects.iter().filter(|(id, _)| ids.contains(id)).map(|&(_, r)| r).chain(comps).reduce(union)
    }
}
