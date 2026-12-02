//! 形状辅助（规则，不画；design/ink.md「好画」）：抬笔后认形状，认出来就换成 kb-domain shape.rs 的标准形状。
//! 差不多直 → 直线；直线末尾折回一个小钩 → 箭头；首尾相接、贴着外接框 → 矩形；首尾相接、贴着内切椭圆 → 椭圆（长短轴相近就是圆）。
//! 偏离的容差 = 外接框对角线 × [stroke] snap，所以大小形状一个标准。只认横平竖直的矩形：手画的斜框少见，认错比不认糟。

use kb_domain::shape;

use super::{fit::seg_dist, follow};

/// 认出的形状：控制点和末端要不要箭头。
pub struct Snapped {
    pub points: Vec<[f64; 3]>,
    pub arrow: bool,
}

/// 箭头的钩最长占杆长的比例；圆和椭圆的分界（长短轴相差的比例）。
const HOOK: f64 = 0.35;
const ROUND: f64 = 0.15;

/// 贴纸拖出来的两个端点：拖得比 `[stroke] deco_size` × `deco_tap` 还短就是点一下，以按下处为中心、默认大小、横着放。
/// 抬笔（kb-app sketch.rs）和拖动中的预览（ink/mod.rs）共用这一条。
pub fn deco_ends(theme: &kb_theme::Theme, a: [f64; 3], b: [f64; 3]) -> [[f64; 3]; 2] {
    let size = f64::from(theme.stroke.deco_size);
    if (b[0] - a[0]).hypot(b[1] - a[1]) < size * f64::from(theme.stroke.deco_tap) {
        let h = size / 2.0;
        [[a[0] - h, a[1], 1.0], [a[0] + h, a[1], 1.0]]
    } else {
        [a, b]
    }
}

/// tol：占对角线的比例，close：首尾多近算闭合（同 [stroke] close）。
pub fn snap(points: &[[f64; 3]], tol: f64, close: f64) -> Option<Snapped> {
    if points.len() < 3 || tol <= 0.0 {
        return None;
    }
    let b = follow::bounds(points);
    let diag = (b[2] - b[0]).hypot(b[3] - b[1]);
    if diag <= 0.0 {
        return None;
    }
    let tol = tol * diag;
    let xy = |p: [f64; 3]| [p[0], p[1]];
    let straight = |ps: &[[f64; 3]]| ps.iter().all(|p| seg_dist(*p, ps[0], ps[ps.len() - 1]) <= tol);
    let (first, last) = (points[0], points[points.len() - 1]);
    if !follow::closed(points, close) {
        if straight(points) {
            return Some(Snapped { points: shape::line(xy(first), xy(last)), arrow: false });
        }
        // 箭头：离起点最远的点是尖，起点到尖是直的，尖之后是一小段回钩。
        let d = |p: [f64; 3]| (p[0] - first[0]).hypot(p[1] - first[1]);
        let tip = (0..points.len()).max_by(|&i, &j| d(points[i]).total_cmp(&d(points[j])))?;
        let shaft = d(points[tip]);
        let hook = points[tip..].iter().map(|p| (p[0] - points[tip][0]).hypot(p[1] - points[tip][1])).fold(0.0, f64::max);
        if tip + 1 < points.len() && straight(&points[..=tip]) && hook > tol && hook <= HOOK * shaft {
            return Some(Snapped { points: shape::line(xy(first), xy(points[tip])), arrow: true });
        }
        return None;
    }
    let to_rect = |p: &[f64; 3]| (p[0] - b[0]).abs().min((p[0] - b[2]).abs()).min((p[1] - b[1]).abs()).min((p[1] - b[3]).abs());
    if points.iter().all(|p| to_rect(p) <= tol) {
        return Some(Snapped { points: shape::rect(b), arrow: false });
    }
    let (cx, cy, rx, ry) = ((b[0] + b[2]) / 2.0, (b[1] + b[3]) / 2.0, (b[2] - b[0]) / 2.0, (b[3] - b[1]) / 2.0);
    let off = |p: &[f64; 3]| (((p[0] - cx) / rx).hypot((p[1] - cy) / ry) - 1.0).abs() * rx.min(ry);
    if rx > 0.0 && ry > 0.0 && points.iter().all(|p| off(p) <= tol) {
        let r = if (rx - ry).abs() <= ROUND * rx.max(ry) { [(rx + ry) / 2.0; 2] } else { [rx, ry] };
        return Some(Snapped { points: shape::ellipse([cx - r[0], cy - r[1], cx + r[0], cy + r[1]]), arrow: false });
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    /// 抖动的方框认成标准矩形，抖动的圆认成圆，直线末尾的小钩认成箭头。
    #[test]
    fn rough_shapes_snap() {
        let wob = |k: usize| ((k * 7919) % 13) as f64 / 13.0 * 4.0 - 2.0;
        let mut boxy = Vec::new();
        for (k, t) in (0..80).map(|k| (k, k as f64 / 80.0)) {
            let (x, y) = match (t * 4.0) as usize { 0 => (t * 4.0 * 200.0, 0.0), 1 => (200.0, (t * 4.0 - 1.0) * 120.0), 2 => (200.0 - (t * 4.0 - 2.0) * 200.0, 120.0), _ => (0.0, 120.0 - (t * 4.0 - 3.0) * 120.0) };
            boxy.push([x + wob(k), y + wob(k + 1), 1.0]);
        }
        boxy.push([3.0, 2.0, 1.0]);
        let r = snap(&boxy, 0.06, 0.22).expect("矩形");
        assert!(!r.arrow && r.points.len() == 10);

        let ring: Vec<[f64; 3]> = (0..=60).map(|k| (k, k as f64 / 60.0 * std::f64::consts::TAU)).map(|(k, a)| [100.0 * a.cos() + wob(k), 96.0 * a.sin() + wob(k + 3), 1.0]).collect();
        let c = snap(&ring, 0.06, 0.22).expect("圆");
        let bx = follow::bounds(&c.points);
        assert!(((bx[2] - bx[0]) - (bx[3] - bx[1])).abs() < 1e-6, "长短轴相近就画成正圆");

        let mut arrow: Vec<[f64; 3]> = (0..=30).map(|k| [k as f64 * 10.0, wob(k), 1.0]).collect();
        arrow.extend([[285.0, -12.0, 1.0], [272.0, -24.0, 1.0]]);
        let a = snap(&arrow, 0.06, 0.22).expect("箭头");
        assert!(a.arrow && a.points.len() == 2);
    }
}
