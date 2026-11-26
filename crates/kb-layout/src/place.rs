//! 放卡和推开（design/space-build.md 一条不变式第 2、5 条）：纯函数，只看矩形。
//! 放卡：放到最相关兄弟旁边的空处；推开：框长大压到兄弟时，把被压到的往外推，移得最少；往下推：页面上落下一块时压到的只往下让。

use kb_domain::Id;

/// 中心点 + 大小。
#[derive(Clone, Copy, Debug)]
pub struct Rect {
    pub c: [f64; 2],
    pub s: [f64; 2],
}

impl Rect {
    /// 两个矩形（各向外让出 `gap`）有没有重叠。
    pub fn overlaps(&self, o: &Rect, gap: f64) -> bool {
        (0..2).all(|a| (self.c[a] - o.c[a]).abs() < (self.s[a] + o.s[a]) / 2.0 + gap)
    }
}

/// 离 `near` 最近、不压到 `taken` 里任何一个的位置（候选点按卡的大小排成格子，一圈一圈往外找）。
/// 圈数只到候选点全落在 `taken` 外接框之外为止（再往外一定空）；万一都没找到，就放在外接框右边外面。
pub fn free_spot(near: [f64; 2], size: [f64; 2], taken: &[Rect], gap: f64) -> [f64; 2] {
    let Some(first) = taken.first() else { return near };
    let step = [size[0] + gap, size[1] + gap];
    let (mut lo, mut hi) = (first.c, first.c);
    for t in taken {
        for a in 0..2 {
            lo[a] = lo[a].min(t.c[a] - t.s[a] / 2.0);
            hi[a] = hi[a].max(t.c[a] + t.s[a] / 2.0);
        }
    }
    let rings = (0..2).map(|a| (((hi[a] - near[a]).max(near[a] - lo[a]).max(0.0) + size[a] + gap) / step[a]).ceil() as i32).max().unwrap_or(0) + 1;
    let free = |c: [f64; 2]| !taken.iter().any(|t| t.overlaps(&Rect { c, s: size }, gap));
    for r in 0..=rings {
        // 第 r 圈：只取边上的格子（四条边各 2r 个），不枚举整个方块。
        let mut ring: Vec<(i32, i32)> = if r == 0 { vec![(0, 0)] } else { (-r..r).flat_map(|k| [(k, -r), (r, k), (-k, r), (-r, -k)]).collect() };
        let at = |(i, j): (i32, i32)| [near[0] + i as f64 * step[0], near[1] + j as f64 * step[1]];
        ring.sort_by(|a, b| dist(at(*a), near).total_cmp(&dist(at(*b), near)));
        if let Some(c) = ring.into_iter().map(at).find(|&c| free(c)) {
            return c;
        }
    }
    [hi[0] + gap + size[0] / 2.0, near[1]]
}

fn dist(a: [f64; 2], b: [f64; 2]) -> f64 {
    (a[0] - b[0]).hypot(a[1] - b[1])
}

/// `fixed` 长大了：把压到它的 `others` 沿穿得最浅的那根轴往外推刚好够；被推动的再去推别人（连锁）。
/// 返回有移动的（id, 新中心）。
pub fn push_apart(fixed: Rect, others: &[(Id, Rect)], gap: f64) -> Vec<(Id, [f64; 2])> {
    let mut at: Vec<(Id, Rect)> = others.to_vec();
    let mut moved: Vec<Id> = Vec::new();
    // 带上推人者的 id：被推的卡再去推别人时会拿自己的旧位置和自己比，必然"重叠"，得跳过自己。
    let mut pending: Vec<(Option<Id>, Rect)> = vec![(None, fixed)];
    // 连锁最多走 4 轮 × 个数：数据再乱也会停。
    let mut budget = others.len() * 4 + 4;
    while let Some((by, f)) = pending.pop() {
        for (id, r) in at.iter_mut() {
            if budget == 0 {
                break;
            }
            if by == Some(*id) || !f.overlaps(r, gap) {
                continue;
            }
            budget -= 1;
            let depth = [0, 1].map(|a| (f.s[a] + r.s[a]) / 2.0 + gap - (r.c[a] - f.c[a]).abs());
            let a = usize::from(depth[1] < depth[0]);
            let sign = if r.c[a] >= f.c[a] { 1.0 } else { -1.0 };
            r.c[a] += sign * depth[a];
            if !moved.contains(id) {
                moved.push(*id);
            }
            pending.push((Some(*id), *r));
        }
    }
    at.into_iter().filter(|(id, _)| moved.contains(id)).map(|(id, r)| (id, r.c)).collect()
}

/// 自建页面的"往下推"（design/views.md「排版」）：`fixed` 落下后，压到它的 `others` 只往下挪，刚好让开 `gap`；
/// 被挪的再去压下面的（连锁，从上往下一遍）。没压到的一个不动，也不往上收。返回有移动的（id, 新中心）。
/// 和 `push_apart` 不同：页面是竖着滚的一列纸，横着推会推出页面外，所以只沿竖轴走。
pub fn push_down(fixed: Rect, others: &[(Id, Rect)], gap: f64) -> Vec<(Id, [f64; 2])> {
    let mut order: Vec<(Id, Rect)> = others.to_vec();
    // 从上往下排：上面的先落定，下面的才知道要让谁。
    order.sort_by(|a, b| (a.1.c[1] - a.1.s[1] / 2.0).total_cmp(&(b.1.c[1] - b.1.s[1] / 2.0)));
    let mut placed = vec![fixed];
    let mut out = Vec::new();
    for (id, mut r) in order {
        let start = r.c[1];
        // 压到谁就落到谁下面，再看新位置有没有压到别的；每次只往下，最多走 placed 那么多步。
        while let Some(p) = placed.iter().find(|p| p.overlaps(&r, gap)) {
            r.c[1] = p.c[1] + (p.s[1] + r.s[1]) / 2.0 + gap;
        }
        if r.c[1] != start {
            out.push((id, r.c));
        }
        placed.push(r);
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn r(x: f64, y: f64) -> Rect {
        Rect { c: [x, y], s: [10.0, 10.0] }
    }

    #[test]
    fn free_spot_avoids_taken() {
        let p = free_spot([0.0, 0.0], [10.0, 10.0], &[r(0.0, 0.0)], 2.0);
        assert!(!r(0.0, 0.0).overlaps(&Rect { c: p, s: [10.0, 10.0] }, 2.0));
        assert_eq!(free_spot([5.0, 5.0], [10.0, 10.0], &[], 2.0), [5.0, 5.0]);
    }

    #[test]
    fn push_apart_chains_and_leaves_far_ones() {
        let f = Rect { c: [0.0, 0.0], s: [20.0, 20.0] };
        let out = push_apart(f, &[(Id(1), r(12.0, 0.0)), (Id(2), r(22.0, 0.0)), (Id(3), r(0.0, 500.0))], 0.0);
        let ids: Vec<u128> = out.iter().map(|(i, _)| i.0).collect();
        assert!(ids.contains(&1) && ids.contains(&2) && !ids.contains(&3));
        assert!(out.iter().find(|(i, _)| i.0 == 1).unwrap().1[0] >= 15.0);
        // 2 只被 1 推开：1 停在 15，2 刚好挪到不压 1 的 25。
        assert_eq!(out.iter().find(|(i, _)| i.0 == 2).unwrap().1, [25.0, 0.0]);
    }

    /// 只压到一张：它只移穿进去的那一点，不会被自己的旧位置再推走。
    #[test]
    fn push_apart_moves_just_enough() {
        let f = Rect { c: [0.0, 0.0], s: [20.0, 20.0] };
        assert_eq!(push_apart(f, &[(Id(1), r(12.0, 0.0))], 0.0), vec![(Id(1), [15.0, 0.0])]);
    }
}
