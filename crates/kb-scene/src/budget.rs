//! 连线预算（roadmap P6 包 ⑥）：屏幕上同时画的连线有上限（主题 [edge] budget）。
//! 排序：和选中、悬停的卡有关 → 已确认的关系先于建议关系 → 两头都已确认 → 权重高；同分时保持快照里的顺序（每帧结果稳定，不闪）。
//! 超出的不画：跨框的关系另由合并线表示（space.rs），格子聚合已退役。
//! 只是规则，不画东西（画在 edge.rs）。

use crate::draw::Point;

pub struct Candidate {
    pub a: Point,
    pub b: Point,
    /// 和选中或悬停的卡相连。
    pub near: bool,
    /// AI 提议、还没确认的关系：排在已确认的后面。
    pub suggested: bool,
    /// 两头的卡都已确认。
    pub confirmed: bool,
    pub weight: f32,
}

/// 要画的候选（下标），按优先级排好、最多 budget 条；其余不画（跨框的关系另有合并线，space.rs）。
pub fn pick(all: &[Candidate], budget: usize) -> Vec<usize> {
    let mut order: Vec<usize> = (0..all.len()).collect();
    order.sort_by(|&i, &j| {
        let (x, y) = (&all[i], &all[j]);
        (y.near, !y.suggested, y.confirmed).cmp(&(x.near, !x.suggested, x.confirmed)).then(y.weight.total_cmp(&x.weight))
    });
    order.truncate(budget);
    order
}
