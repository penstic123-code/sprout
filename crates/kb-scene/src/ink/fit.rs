//! 笔迹的采样、平滑、曲线拟合（规则，不画）。拖动时 `push` 按间距取点；抬笔时 `finish` 平滑再简化（Ramer–Douglas–Peucker），
//! 只留控制点落库；画的时候 `curve` 用 Catmull-Rom 把控制点连成曲线，按屏幕上的长度细分，所以放大后仍然圆滑（矢量）。
//! 点是 [x, y, 压力]。

/// 拖动中加一个点：离上一个点不到 gap 就不要。
pub fn push(points: &mut Vec<[f64; 3]>, p: [f64; 3], gap: f64) {
    if points.last().is_none_or(|q| (p[0] - q[0]).hypot(p[1] - q[1]) >= gap) {
        points.push(p);
    }
}

/// 抬笔后：每个点和前后各 `smooth` 个点取平均（两端不动），再按容差简化。
pub fn finish(points: &[[f64; 3]], smooth: usize, tolerance: f64) -> Vec<[f64; 3]> {
    let n = points.len();
    let avg: Vec<[f64; 3]> = (0..n)
        .map(|i| {
            if i == 0 || i + 1 == n {
                return points[i];
            }
            let w = smooth.min(i).min(n - 1 - i);
            let win = &points[i - w..=i + w];
            let mut s = [0.0; 3];
            for q in win {
                (0..3).for_each(|j| s[j] += q[j]);
            }
            s.map(|v| v / win.len() as f64)
        })
        .collect();
    let mut keep = vec![false; n];
    if n > 0 {
        keep[0] = true;
        keep[n - 1] = true;
        rdp(&avg, 0, n - 1, tolerance, &mut keep);
    }
    avg.into_iter().zip(keep).filter_map(|(p, k)| k.then_some(p)).collect()
}

fn rdp(p: &[[f64; 3]], a: usize, b: usize, tol: f64, keep: &mut [bool]) {
    if b <= a + 1 {
        return;
    }
    let (far, d) = (a + 1..b).map(|i| (i, seg_dist(p[i], p[a], p[b]))).fold((a, -1.0), |m, x| if x.1 > m.1 { x } else { m });
    if d > tol {
        keep[far] = true;
        rdp(p, a, far, tol, keep);
        rdp(p, far, b, tol, keep);
    }
}

/// 点到线段的距离（只看 x、y）。
pub fn seg_dist(p: [f64; 3], a: [f64; 3], b: [f64; 3]) -> f64 {
    let (dx, dy) = (b[0] - a[0], b[1] - a[1]);
    let len2 = dx * dx + dy * dy;
    let t = if len2 > 0.0 { (((p[0] - a[0]) * dx + (p[1] - a[1]) * dy) / len2).clamp(0.0, 1.0) } else { 0.0 };
    (p[0] - a[0] - t * dx).hypot(p[1] - a[1] - t * dy)
}

/// Catmull-Rom：曲线经过每个控制点，相邻输出点大约隔 step（和点同一个坐标系）。压力跟着线性插值。
pub fn curve(points: &[[f64; 3]], step: f64) -> Vec<[f64; 3]> {
    let n = points.len();
    if n < 3 || step <= 0.0 {
        return points.to_vec();
    }
    let at = |i: isize| points[i.clamp(0, n as isize - 1) as usize];
    let mut out = Vec::with_capacity(n * 4);
    for i in 0..n - 1 {
        let (p0, p1, p2, p3) = (at(i as isize - 1), at(i as isize), at(i as isize + 1), at(i as isize + 2));
        let len = (p2[0] - p1[0]).hypot(p2[1] - p1[1]);
        let steps = (len / step).ceil().max(1.0) as usize;
        for s in 0..steps {
            let t = s as f64 / steps as f64;
            let (t2, t3) = (t * t, t * t * t);
            let c = |j: usize| 0.5 * (2.0 * p1[j] + (p2[j] - p0[j]) * t + (2.0 * p0[j] - 5.0 * p1[j] + 4.0 * p2[j] - p3[j]) * t2 + (3.0 * p1[j] - p0[j] - 3.0 * p2[j] + p3[j]) * t3);
            out.push([c(0), c(1), p1[2] + (p2[2] - p1[2]) * t]);
        }
    }
    out.push(points[n - 1]);
    out
}
