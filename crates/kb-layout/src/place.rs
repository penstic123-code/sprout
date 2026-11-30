//! 放卡和往下推：纯函数，只看矩形。
//! 放卡（design/space-build.md 一条不变式第 2 条）：放到最相关兄弟旁边的空处；往下推：页面上落下一块时压到的只往下让。
//! 白板上框长大不推兄弟（第 5 条）：放好的位置自动规则不改，只有明着的 `move` 改（用户，或聊天 AI：主人 2026-11-27 起 AI 能挪任何板上的卡，design/ai-demo.md「AI 权限」）。

use kb_domain::Id;

/// 中心点 + 大小。
#[derive(Clone, Copy, Debug, PartialEq)]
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
    let (_, hi) = extent(first, taken);
    free_spot_in(near, size, taken, gap, None).unwrap_or([hi[0] + gap + size[0] / 2.0, near[1]])
}

/// 同上，但整张卡必须落在 `within` 里面（容器的框身，`room` 第 1 步）；里面没有空处就是 None。
/// `within` 为 None 时不限范围，找法同 `free_spot`（没有 `taken` 就是 `near`，圈数用尽返回 None）。
pub fn free_spot_in(near: [f64; 2], size: [f64; 2], taken: &[Rect], gap: f64, within: Option<Rect>) -> Option<[f64; 2]> {
    let Some(first) = within.as_ref().or(taken.first()) else { return Some(near) };
    let (mut lo, mut hi) = extent(first, taken);
    if let Some(w) = within {
        for a in 0..2 {
            lo[a] = lo[a].min(w.c[a] - w.s[a] / 2.0);
            hi[a] = hi[a].max(w.c[a] + w.s[a] / 2.0);
        }
    }
    let step = [size[0] + gap, size[1] + gap];
    let rings = (0..2).map(|a| (((hi[a] - near[a]).max(near[a] - lo[a]).max(0.0) + size[a] + gap) / step[a]).ceil() as i32).max().unwrap_or(0) + 1;
    let inside = |c: [f64; 2]| within.is_none_or(|w| (0..2).all(|a| (c[a] - w.c[a]).abs() + size[a] / 2.0 <= w.s[a] / 2.0 + 1e-9));
    let free = |c: [f64; 2]| inside(c) && !taken.iter().any(|t| t.overlaps(&Rect { c, s: size }, gap));
    for r in 0..=rings {
        // 第 r 圈：只取边上的格子（四条边各 2r 个），不枚举整个方块。
        let mut ring: Vec<(i32, i32)> = if r == 0 { vec![(0, 0)] } else { (-r..r).flat_map(|k| [(k, -r), (r, k), (-k, r), (-r, -k)]).collect() };
        let at = |(i, j): (i32, i32)| [near[0] + i as f64 * step[0], near[1] + j as f64 * step[1]];
        ring.sort_by(|a, b| dist(at(*a), near).total_cmp(&dist(at(*b), near)));
        if let Some(c) = ring.into_iter().map(at).find(|&c| free(c)) {
            return Some(c);
        }
    }
    None
}

/// `taken`（加上起点 `first`）的外接框：(左上, 右下)。
fn extent(first: &Rect, taken: &[Rect]) -> ([f64; 2], [f64; 2]) {
    let (mut lo, mut hi) = ([0, 1].map(|a| first.c[a] - first.s[a] / 2.0), [0, 1].map(|a| first.c[a] + first.s[a] / 2.0));
    for t in taken {
        for a in 0..2 {
            lo[a] = lo[a].min(t.c[a] - t.s[a] / 2.0);
            hi[a] = hi[a].max(t.c[a] + t.s[a] / 2.0);
        }
    }
    (lo, hi)
}

fn dist(a: [f64; 2], b: [f64; 2]) -> f64 {
    (a[0] - b[0]).hypot(a[1] - b[1])
}

/// 把刚拖进框里的卡放进不重叠的位置（只压到已有卡时才让开）：
/// 没压到任何 `taken` 直接返回 `drop`；压到了就顺着拖入来源方向 `from - drop` 的主轴，
/// 贴在挡路那张卡的那一侧（留 `gap`）并副轴对齐；若那边还有卡，继续沿同一方向往外推直到空位。
pub fn avoid_along(drop: [f64; 2], from: [f64; 2], size: [f64; 2], taken: &[Rect], gap: f64) -> [f64; 2] {
    let overlaps = |c: [f64; 2]| taken.iter().filter(|t| t.overlaps(&Rect { c, s: size }, gap)).copied().collect::<Vec<_>>();
    let hits = overlaps(drop);
    if hits.is_empty() {
        return drop;
    }
    let d = [from[0] - drop[0], from[1] - drop[1]];
    let (axis, sign) = if d[0].abs() >= d[1].abs() {
        (0, if d[0] >= 0.0 { 1.0 } else { -1.0 })
    } else {
        (1, if d[1] >= 0.0 { 1.0 } else { -1.0 })
    };
    let other = 1 - axis;
    let anchor = hits.into_iter().max_by(|a, b| (a.c[axis] * sign).total_cmp(&(b.c[axis] * sign))).expect("hits 非空");
    let mut c = drop;
    c[other] = anchor.c[other];
    c[axis] = anchor.c[axis] + sign * ((anchor.s[axis] + size[axis]) / 2.0 + gap);
    for _ in 0..taken.len() {
        let Some(far) = overlaps(c).into_iter().max_by(|a, b| (a.c[axis] * sign).total_cmp(&(b.c[axis] * sign))) else {
            break;
        };
        c[axis] = far.c[axis] + sign * ((far.s[axis] + size[axis]) / 2.0 + gap);
    }
    c
}

/// 自建页面的"往下推"（design/views.md「排版」）：`fixed` 落下后，压到它的 `others` 只往下挪，刚好让开 `gap`；
/// 被挪的再去压下面的（连锁，从上往下一遍）。没压到的一个不动，也不往上收。返回有移动的（id, 新中心）。
/// 只沿竖轴走：页面是竖着滚的一列纸，横着推会推出页面外。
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
    fn avoid_along_respects_empty_and_incoming_direction() {
        // 落空地：留在原地。
        assert_eq!(avoid_along([30.0, 0.0], [100.0, 0.0], [10.0, 10.0], &[r(0.0, 0.0)], 2.0), [30.0, 0.0]);
        // 从右边拖进压到已有卡：贴到它的右边、纵坐标对齐。
        assert_eq!(avoid_along([3.0, 2.0], [50.0, 2.0], [10.0, 10.0], &[r(0.0, 0.0)], 2.0), [12.0, 0.0]);
        // 从左边拖进压到已有卡：贴到它的左边。
        assert_eq!(avoid_along([-3.0, 1.0], [-50.0, 1.0], [10.0, 10.0], &[r(0.0, 0.0)], 2.0), [-12.0, 0.0]);
        // 从右边拖进，右边已经有第二张卡：继续往右跨过第二张卡。
        assert_eq!(avoid_along([3.0, 0.0], [50.0, 0.0], [10.0, 10.0], &[r(0.0, 0.0), r(12.0, 0.0)], 2.0), [24.0, 0.0]);
    }
}
