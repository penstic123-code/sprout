//! 连线预算（roadmap P6 包 ⑥）：屏幕上同时画的连线有上限（主题 [edge] budget）。
//! 排序：和选中、悬停的卡有关 → 已确认的关系先于建议关系 → 两头都已确认 → 权重高；同分时保持快照里的顺序（每帧结果稳定，不闪）。
//! 超出的按两头落在哪对格子里分组，一组两条以上合成一条聚合线，单独一条的不画。
//! 只是规则，不画东西（画在 edge.rs）。

use std::collections::HashMap;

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

pub struct Picked {
    /// 要画的候选（下标）。
    pub keep: Vec<usize>,
    /// 聚合线：两头的平均位置和条数。
    pub bundles: Vec<(Point, Point, usize)>,
}

pub fn pick(all: &[Candidate], budget: usize, cell: f32) -> Picked {
    let mut order: Vec<usize> = (0..all.len()).collect();
    order.sort_by(|&i, &j| {
        let (x, y) = (&all[i], &all[j]);
        (y.near, !y.suggested, y.confirmed).cmp(&(x.near, !x.suggested, x.confirmed)).then(y.weight.total_cmp(&x.weight))
    });
    let rest = order.split_off(budget.min(order.len()));
    let cell_of = |p: Point| ((p[0] / cell).floor() as i64, (p[1] / cell).floor() as i64);
    // 无向：两个格子排好序当键，两头也按同样的顺序累加。
    let mut groups: HashMap<((i64, i64), (i64, i64)), ([f32; 4], usize)> = HashMap::new();
    for i in rest {
        let (mut a, mut b) = (all[i].a, all[i].b);
        let (mut ca, mut cb) = (cell_of(a), cell_of(b));
        if ca > cb {
            (a, b, ca, cb) = (b, a, cb, ca);
        }
        let g = groups.entry((ca, cb)).or_insert(([0.0; 4], 0));
        g.0 = [g.0[0] + a[0], g.0[1] + a[1], g.0[2] + b[0], g.0[3] + b[1]];
        g.1 += 1;
    }
    let mut bundles: Vec<_> = groups
        .into_iter()
        .filter(|(k, (_, n))| *n >= 2 && k.0 != k.1)
        .map(|(_, (s, n))| {
            let f = n as f32;
            ([s[0] / f, s[1] / f], [s[2] / f, s[3] / f], n)
        })
        .collect();
    // HashMap 的顺序每次不同；按位置排好，画的顺序就稳定。
    bundles.sort_by(|x, y| x.0[0].total_cmp(&y.0[0]).then(x.0[1].total_cmp(&y.0[1])));
    Picked { keep: order, bundles }
}
