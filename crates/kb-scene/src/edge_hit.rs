//! 连线的命中：上一帧画出来的、能用 connect 改的线（语义关系和包含，屏幕坐标），鼠标离哪条最近、又在容差内。
//! 建议线悬停出确认 / 拒绝按钮，双击任何一条写批注。只是查找，不画；按钮由 kb-ui 画在线的中点。

use kb_domain::Id;

use crate::draw::Point;

/// 一条画出来的线。ty 是 connect 的 type（语义关系的类型，包含是 child）；suggested：AI 建议、等用户确认的线；note 是线上现有的批注。
#[derive(Clone, Debug, PartialEq)]
pub struct EdgeLine {
    pub from: Id,
    pub to: Id,
    pub ty: String,
    pub suggested: bool,
    pub note: Option<String>,
    /// 画出来的折线（route.rs 的拐点）。
    pub path: Vec<Point>,
}

impl EdgeLine {
    /// 沿折线走一半的位置（按钮放在这里）。
    pub fn mid(&self) -> Point {
        let seg = |w: &[Point]| (w[1][0] - w[0][0]).hypot(w[1][1] - w[0][1]);
        let mut rest = self.path.windows(2).map(seg).sum::<f32>() / 2.0;
        for w in self.path.windows(2) {
            let l = seg(w);
            if rest <= l && l > 0.0 {
                let t = rest / l;
                return [w[0][0] + (w[1][0] - w[0][0]) * t, w[0][1] + (w[1][1] - w[0][1]) * t];
            }
            rest -= l;
        }
        self.path[0]
    }

    fn dist(&self, p: Point) -> f32 {
        self.path.windows(2).map(|w| dist(p, w[0], w[1])).fold(f32::INFINITY, f32::min)
    }
}

#[derive(Default)]
pub struct Lines {
    pub lines: Vec<EdgeLine>,
    /// 容差（物理像素）：画的那一帧按主题 [edge] hover 乘 dpr 记下。
    pub tolerance: f32,
}

impl Lines {
    pub fn near(&self, p: Point) -> Option<&EdgeLine> {
        self.lines.iter().map(|s| (s, s.dist(p))).filter(|(_, d)| *d <= self.tolerance).min_by(|x, y| x.1.total_cmp(&y.1)).map(|(s, _)| s)
    }
}

/// 点到线段的距离。
fn dist(p: Point, a: Point, b: Point) -> f32 {
    let (dx, dy) = (b[0] - a[0], b[1] - a[1]);
    let len2 = dx * dx + dy * dy;
    let t = if len2 > 0.0 { (((p[0] - a[0]) * dx + (p[1] - a[1]) * dy) / len2).clamp(0.0, 1.0) } else { 0.0 };
    (p[0] - a[0] - t * dx).hypot(p[1] - a[1] - t * dy)
}
