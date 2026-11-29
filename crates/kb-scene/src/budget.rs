//! 连线预算（roadmap P6 包 ⑥）：屏幕上同时画的连线有上限（主题 [edge] budget），关系线和合并线算在一起：
//! 只管关系线的话，一张大地图的远看会画出几千条合并线。
//! 排序：和选中、悬停的卡有关 → 已确认的关系先于建议关系 → 两头都已确认 → 权重高 → `reach` 大 → `tie` 小；
//! 全同分时保持传进来的先后。超出的不画。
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
    /// 合并线两头里小的那头在屏上多大（半周长）：名额先给屏上大的框之间，缩得很小的框里的线让出来。关系线记 0。
    pub reach: f32,
    /// 合并线按两头定先后：一样大的框很多，靠传进来的先后定的话，画的先后一变名额就换人、线会闪。关系线记 (0, 0)。
    pub tie: (usize, usize),
}

/// 要画的候选（下标），按优先级排好、最多 budget 条；其余不画（跨框的关系另有合并线，space.rs）。
pub fn pick(all: &[Candidate], budget: usize) -> Vec<usize> {
    let mut order: Vec<usize> = (0..all.len()).collect();
    order.sort_by(|&i, &j| {
        let (x, y) = (&all[i], &all[j]);
        (y.near, !y.suggested, y.confirmed).cmp(&(x.near, !x.suggested, x.confirmed)).then(y.weight.total_cmp(&x.weight)).then(y.reach.total_cmp(&x.reach)).then(x.tie.cmp(&y.tie))
    });
    order.truncate(budget);
    order
}
