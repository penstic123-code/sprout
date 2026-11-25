//! 连线的命中：上一帧画出来的、能用 connect 改的线（语义关系，屏幕坐标），鼠标离哪条最近、又在容差内。
//! 建议线悬停出确认 / 拒绝按钮，双击确认的线写批注。只是查找，不画；按钮由 kb-ui 画在线的中点。

use std::sync::Arc;

use kb_domain::{Id, Relation, RelationKind, Snapshot};

use crate::draw::Point;

/// 一条画出来的线：它是快照里第 rel 条关系（只有语义关系，connect 能改的就是它）和画出来的折线（route.rs 的拐点）。
/// 类型、批注、状态用到时从快照取（Lines::relation），不在每帧的线上复制。
#[derive(Clone, Debug, PartialEq)]
pub struct EdgeLine {
    pub rel: usize,
    pub path: Vec<Point>,
}

/// 一条语义关系的身份：（起点、终点、类型）。跨帧记住一条线用它，不用下标（快照一换下标就变）。
#[derive(Clone, Debug, PartialEq)]
pub struct EdgeKey {
    pub from: Id,
    pub to: Id,
    pub ty: String,
}

impl EdgeKey {
    /// 语义关系的身份；EdgeLine 只收语义关系，所以调用方给的一定是。
    pub fn of(rel: &Relation) -> Self {
        let RelationKind::Semantic(ty) = &rel.kind else { unreachable!("EdgeLine 只收语义关系") };
        Self { from: rel.from, to: rel.to, ty: ty.clone() }
    }

    pub fn is(&self, rel: &Relation) -> bool {
        rel.from == self.from && rel.to == self.to && matches!(&rel.kind, RelationKind::Semantic(t) if *t == self.ty)
    }
}

impl EdgeLine {
    /// 沿折线走一半的位置（按钮、批注放在这里）。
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
    /// 这些线画的那份快照（EdgeLine.rel 指它）。
    pub snap: Option<Arc<Snapshot>>,
}

impl Lines {
    pub fn relation(&self, line: &EdgeLine) -> &Relation {
        &self.snap.as_ref().expect("有线就有快照").relations[line.rel]
    }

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
