//! 建议关系线的命中：上一帧画出来的建议线（屏幕坐标），鼠标离哪条最近、又在容差内。
//! 只是查找，不画；按钮由 kb-app 用 kb-ui 画在线的中点。

use kb_domain::Id;

use crate::draw::Point;

/// 一条画出来的建议线。ty 是语义关系的类型。
#[derive(Clone, Debug, PartialEq)]
pub struct Suggestion {
    pub from: Id,
    pub to: Id,
    pub ty: String,
    pub a: Point,
    pub b: Point,
}

impl Suggestion {
    pub fn mid(&self) -> Point {
        [(self.a[0] + self.b[0]) / 2.0, (self.a[1] + self.b[1]) / 2.0]
    }
}

#[derive(Default)]
pub struct Lines {
    pub lines: Vec<Suggestion>,
    /// 容差（物理像素）：画的那一帧按主题 [edge] hover 乘 dpr 记下。
    pub tolerance: f32,
}

impl Lines {
    pub fn near(&self, p: Point) -> Option<&Suggestion> {
        self.lines.iter().map(|s| (s, dist(p, s.a, s.b))).filter(|(_, d)| *d <= self.tolerance).min_by(|x, y| x.1.total_cmp(&y.1)).map(|(s, _)| s)
    }
}

/// 点到线段的距离。
fn dist(p: Point, a: Point, b: Point) -> f32 {
    let (dx, dy) = (b[0] - a[0], b[1] - a[1]);
    let len2 = dx * dx + dy * dy;
    let t = if len2 > 0.0 { (((p[0] - a[0]) * dx + (p[1] - a[1]) * dy) / len2).clamp(0.0, 1.0) } else { 0.0 };
    (p[0] - a[0] - t * dx).hypot(p[1] - a[1] - t * dy)
}
