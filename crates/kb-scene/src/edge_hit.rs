//! 连线的命中：上一帧画出来的、能用 connect 改的线（语义关系，屏幕坐标），鼠标离哪条最近、又在容差内。
//! 建议线悬停出确认 / 拒绝按钮，双击确认的线写批注，按住线中点的把手拖弯它（design/line-bend.md）。只是查找，不画；按钮由 kb-ui 画在线的中点。

use std::sync::Arc;

use kb_domain::{Id, Relation, RelationKind, RelationStatus, Snapshot};

use crate::draw::{Point, Rect, contains, inset};

/// 一条画出来的线：它是快照里第 rel 条关系（只有语义关系，connect 能改的就是它）和画出来的折线（route.rs 的拐点）。
/// 类型、批注、状态用到时从快照取（Lines::relation），不在每帧的线上复制。
#[derive(Clone, Debug, PartialEq)]
pub struct EdgeLine {
    pub rel: usize,
    /// 至少两个点：route::line 画不出（不足两点）的线不会走到这里，mid / past 因此不必防空。
    pub path: Vec<Point>,
    /// 两头卡片的中心（屏幕坐标）：弯法的弦（kb_domain::Bend），拖把手松手时用它把屏幕点换成弯法。
    pub ends: [Point; 2],
    /// 把手本来的位置：折线中间那段上的一点（kb-scene `route::line`）；弯法记的就是它（kb_domain::Bend）。
    pub through: Point,
    /// 把手画在哪、按哪算命中：平时就是 through；线上有批注时挪到批注外面（`past`）。
    pub handle: Point,
    /// 这条线现在是手动弯过的（双击把手回到自动走线只对它有意义）。
    pub bent: bool,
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

    /// 从线的后半段起，第一个离开矩形 r（四周再放宽 margin）的点：把手让开批注用。
    /// 批注比半条线还长、一直盖到终点时取终点。
    pub fn past(&self, r: Rect, margin: f32) -> Point {
        let zone = inset(r, -margin);
        let out = |p: &&Point| !contains(zone, **p);
        *self.path[self.path.len() / 2..].iter().find(out).unwrap_or(&self.path[self.path.len() - 1])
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
    /// 把手的命中距离（物理像素）：主题 [edge] handle_hit 乘 dpr。
    pub handle_hit: f32,
    /// 这些线画的那份快照（EdgeLine.rel 指它）。
    pub snap: Option<Arc<Snapshot>>,
}

impl Lines {
    pub fn relation(&self, line: &EdgeLine) -> &Relation {
        &self.snap.as_ref().expect("有线就有快照").relations[line.rel]
    }

    /// 鼠标按在哪条线的把手上。建议线没有把手：它的中点放确认 / 拒绝按钮。
    pub fn handle_at(&self, p: Point) -> Option<&EdgeLine> {
        self.lines
            .iter()
            .filter(|l| self.relation(l).status != RelationStatus::Suggested)
            .map(|l| (l, (l.handle[0] - p[0]).hypot(l.handle[1] - p[1])))
            .filter(|(_, d)| *d <= self.handle_hit)
            .min_by(|x, y| x.1.total_cmp(&y.1))
            .map(|(l, _)| l)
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
