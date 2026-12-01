//! 语义笔迹（规则，不画）：笔迹首尾够近就是一个圈，圈里的卡记成成员；之后卡移动，圈按成员当前位置重建。
//! 重建 = 把画下时成员中心的外接框（anchor）映射到现在的外接框，并保持圈和卡之间原来的空隙，
//! 所以手画的样子留着，只是跟着卡伸缩、平移。

use kb_domain::{Id, Snapshot, Stroke};

/// 首尾离得够近（占外接框对角线的比例不超过 close）就算圈。
pub fn closed(points: &[[f64; 3]], close: f64) -> bool {
    let (Some(a), Some(b)) = (points.first(), points.last()) else { return false };
    let [x0, y0, x1, y1] = bounds(points);
    let diag = (x1 - x0).hypot(y1 - y0);
    diag > 0.0 && (a[0] - b[0]).hypot(a[1] - b[1]) <= close * diag
}

/// 点在多边形里（奇偶规则，多边形自动闭合）。
pub fn inside(poly: &[[f64; 3]], p: [f64; 2]) -> bool {
    let mut odd = false;
    let n = poly.len();
    for i in 0..n {
        let (a, b) = (poly[i], poly[(i + n - 1) % n]);
        if (a[1] > p[1]) != (b[1] > p[1]) && p[0] < (b[0] - a[0]) * (p[1] - a[1]) / (b[1] - a[1]) + a[0] {
            odd = !odd;
        }
    }
    odd
}

/// 圈里的实例（中心在圈内的，只看 `space` 这个空间的子项：别的空间的位置不是同一套坐标）；`at` 给实例现在的中心（拖动预览时和快照不同）。
pub fn enclosed(snap: &Snapshot, space: Option<Id>, poly: &[[f64; 3]], at: &dyn Fn(&kb_domain::Instance) -> [f64; 2]) -> Vec<Id> {
    snap.instances.iter().filter(|i| i.parent == space && inside(poly, at(i))).map(|i| i.id).collect()
}

/// 语义笔迹现在该画在哪。成员都不在了（被删）或是空间笔迹，就照原样。`at` 给成员现在的卡片矩形（世界坐标）。
pub fn place(s: &Stroke, at: &dyn Fn(Id) -> Option<[f64; 4]>) -> Vec<[f64; 3]> {
    let now: Vec<[f64; 4]> = s.members.iter().filter_map(|m| at(*m)).collect();
    let (Some(old), false) = (s.anchor, now.is_empty()) else { return s.points.clone() };
    if s.fit {
        // 九宫格：参照框里的部分跟着框伸缩，框外的部分保持到最近那条边的距离。
        let new = now.iter().fold(now[0], |b, r| [b[0].min(r[0]), b[1].min(r[1]), b[2].max(r[2]), b[3].max(r[3])]);
        let map = |v: f64, j: usize| {
            let (o0, o1, n0, n1) = (old[j], old[j + 2], new[j], new[j + 2]);
            if v < o0 {
                n0 - (o0 - v)
            } else if v > o1 {
                n1 + (v - o1)
            } else if o1 > o0 {
                n0 + (v - o0) / (o1 - o0) * (n1 - n0)
            } else {
                n0 + (v - o0)
            }
        };
        return s.points.iter().map(|p| [map(p[0], 0), map(p[1], 1), p[2]]).collect();
    }
    let centers: Vec<[f64; 2]> = now.iter().map(|r| [(r[0] + r[2]) / 2.0, (r[1] + r[3]) / 2.0]).collect();
    let first = centers[0];
    let new = centers.iter().fold([first[0], first[1], first[0], first[1]], |b, p| [b[0].min(p[0]), b[1].min(p[1]), b[2].max(p[0]), b[3].max(p[1])]);
    let whole = bounds(&s.points);
    // 每个轴：圈的宽 W 里有 w 是成员之间的距离，其余是空隙；成员距离变成 w' 时圈宽变成 W - w + w'。
    let axis = |j: usize| {
        let (w_all, w_old, w_new) = (whole[j + 2] - whole[j], old[j + 2] - old[j], new[j + 2] - new[j]);
        let scale = if w_all > 0.0 { ((w_all - w_old + w_new) / w_all).max(0.0) } else { 1.0 };
        ((old[j] + old[j + 2]) / 2.0, (new[j] + new[j + 2]) / 2.0, scale)
    };
    let (ax, ay) = (axis(0), axis(1));
    s.points.iter().map(|p| [ax.1 + (p[0] - ax.0) * ax.2, ay.1 + (p[1] - ay.0) * ay.2, p[2]]).collect()
}

/// 外接框 [x0, y0, x1, y1]（只看 x、y）。
pub fn bounds(points: &[[f64; 3]]) -> [f64; 4] {
    points.iter().fold([f64::MAX, f64::MAX, f64::MIN, f64::MIN], |b, p| [b[0].min(p[0]), b[1].min(p[1]), b[2].max(p[0]), b[3].max(p[1])])
}

#[cfg(test)]
mod tests {
    use kb_domain::Instance;

    use super::*;

    /// 圈住两张卡；一张往右挪 100，圈的右边跟着往右伸 100，左边不动，仍然圈住两张。
    #[test]
    fn semantic_stroke_follows_members() {
        let inst = |n: u128, x: f64| Instance { id: Id(n), node: Id(n), region: Id(9), parent: None, pos: [x, 0.0], size: None, style: None, pad: None, z: None };
        let mut snap = Snapshot { instances: vec![inst(1, 0.0), inst(2, 100.0)], ..Snapshot::default() };
        let ring: Vec<[f64; 3]> = (0..=40).map(|k| k as f64 / 40.0 * std::f64::consts::TAU).map(|t| [50.0 + 120.0 * t.cos(), 80.0 * t.sin(), 1.0]).collect();
        assert!(closed(&ring, 0.2));
        let members = enclosed(&snap, None, &ring, &|i| i.pos);
        assert_eq!(members, vec![Id(1), Id(2)]);
        let s = Stroke { members, anchor: Some(bounds(&[[0.0, 0.0, 1.0], [100.0, 0.0, 1.0]])), ..Stroke::new(Id(3), Id(9), "pen", ring) };

        snap.instances[1].pos = [200.0, 0.0];
        let pos = |id: Id| snap.instances.iter().find(|i| i.id == id).map(|i| [i.pos[0], i.pos[1], i.pos[0], i.pos[1]]);
        let now = place(&s, &pos);
        let [x0, _, x1, _] = bounds(&now);
        assert!((x0 - -70.0).abs() < 1e-6 && (x1 - 270.0).abs() < 1e-6, "{x0} {x1}");
        assert!(snap.instances.iter().all(|i| inside(&now, i.pos)));
    }
}
