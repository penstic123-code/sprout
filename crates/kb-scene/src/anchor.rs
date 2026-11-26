//! 连接点：悬停的卡四边中点（route.rs 的走线就从这四个点出发）各一个小墨点；从点上按下、拖到另一张卡上就连线。
//! 只算位置、画点、查命中；拖线的手势在 kb-app interact.rs，写库走 connect。

use kb_domain::Id;
use kb_theme::Edges;

use crate::draw::{Point, Prim, Rect};

/// 上一帧悬停的那张卡：谁、画在哪（屏幕矩形）、鼠标离连接点多近算按在上面（物理像素）。
pub struct Anchors {
    pub inst: Id,
    pub rect: Rect,
    pub hit: f32,
}

/// 矩形四边的中点：上、右、下、左。
pub fn points(r: Rect) -> [Point; 4] {
    let (x, y) = ((r[0] + r[2]) / 2.0, (r[1] + r[3]) / 2.0);
    [[x, r[1]], [r[2], y], [x, r[3]], [r[0], y]]
}

impl Anchors {
    /// p 在某个连接点的命中范围里：返回离 p 最近的那个点。只算卡片外侧那一半，卡里面按下照常是选中、拖卡、双击编辑。
    pub fn at(&self, p: Point) -> Option<Point> {
        let r = self.rect;
        if p[0] >= r[0] && p[0] <= r[2] && p[1] >= r[1] && p[1] <= r[3] {
            return None;
        }
        let d = |q: &Point| (q[0] - p[0]).hypot(q[1] - p[1]);
        points(self.rect).into_iter().filter(|q| d(q) <= self.hit).min_by(|a, b| d(a).total_cmp(&d(b)))
    }
}

/// 四个小墨点。
pub fn paint(out: &mut Vec<Prim>, r: Rect, style: &Edges, dpr: f32) {
    let k = style.anchor_radius * dpr;
    for [x, y] in points(r) {
        out.push(Prim::Fill { rect: [x - k, y - k, x + k, y + k], radius: k, corner: 1.0, color: style.anchor_color.0 });
    }
}
