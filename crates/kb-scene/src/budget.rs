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

/// 要画的候选（下标），按优先级排好：与选中或激活悬停对象相关的（`near`）绝不被预算截断（design/map.md R7），
/// 其余非相关候选按优先级截断到剩余预算；超出的不画（跨框的关系另有合并线，space.rs）。
pub fn pick(all: &[Candidate], budget: usize) -> Vec<usize> {
    let cmp = |&i: &usize, &j: &usize| {
        let (x, y) = (&all[i], &all[j]);
        (!y.suggested, y.confirmed)
            .cmp(&(!x.suggested, x.confirmed))
            .then_with(|| y.weight.total_cmp(&x.weight))
            .then_with(|| y.reach.total_cmp(&x.reach))
            .then_with(|| x.tie.cmp(&y.tie))
            .then_with(|| i.cmp(&j))
    };
    let (mut near, mut rest): (Vec<usize>, Vec<usize>) = (0..all.len()).partition(|&i| all[i].near);
    near.sort_unstable_by(cmp);
    let keep = budget.saturating_sub(near.len());
    if keep == 0 { return near; }
    // 全景可能有上万条候选。只排最终可见的那部分，原下标作末位比较，等分时仍按输入顺序。
    if keep < rest.len() {
        rest.select_nth_unstable_by(keep, cmp);
        rest.truncate(keep);
    }
    rest.sort_unstable_by(cmp);
    near.extend(rest);
    near
}

#[cfg(test)]
mod tests {
    use super::*;

    fn cand(near: bool, weight: f32) -> Candidate {
        Candidate { a: [0.0, 0.0], b: [10.0, 10.0], near, suggested: false, confirmed: true, weight, reach: 0.0, tie: (0, 0) }
    }

    /// R7：选中或悬停对象的关系绝不被预算截断，非相关线仍受预算限制。
    #[test]
    fn near_edges_never_truncated_by_budget() {
        let all = vec![cand(true, 1.0), cand(true, 2.0), cand(true, 3.0), cand(false, 9.0), cand(false, 8.0)];
        // 预算只有 2，但 3 条 near 必须全部保留，非 near 被截断。
        let picked = pick(&all, 2);
        assert_eq!(picked, vec![2, 1, 0]);
        // 预算为 4 时，3 条 near 全部保留 + 1 条最高权重的非 near。
        let picked4 = pick(&all, 4);
        assert_eq!(picked4, vec![2, 1, 0, 3]);
    }

    #[test]
    fn partial_selection_matches_full_stable_order_even_at_ties() {
        let all: Vec<_> = (0..10_000).map(|i| {
            let mut c = cand(i % 211 == 0, (i % 3) as f32);
            c.confirmed = i % 5 != 0;
            c.suggested = i % 7 == 0;
            c.reach = (i % 4) as f32;
            c.tie = (i % 3, i % 2);
            c
        }).collect();
        let mut ordered: Vec<_> = (0..all.len()).collect();
        ordered.sort_by(|&i, &j| {
            let (x, y) = (&all[i], &all[j]);
            (y.near, !y.suggested, y.confirmed).cmp(&(x.near, !x.suggested, x.confirmed))
                .then(y.weight.total_cmp(&x.weight)).then(y.reach.total_cmp(&x.reach)).then(x.tie.cmp(&y.tie))
        });
        let near = all.iter().filter(|c| c.near).count();
        for budget in [0, 1, near, near + 1, 120, 250, all.len() - 1, all.len(), all.len() + 1] {
            assert_eq!(pick(&all, budget), ordered[..budget.max(near).min(all.len())]);
        }
        assert!(pick(&[], 0).is_empty());
    }
}
