//! 连接点：悬停的卡四边中点（route.rs 的走线就从这四个点出发）各一个小墨点；从点上按下、拖到另一张卡上就连线。
//! 只算位置、画点、查命中；拖线的手势在 kb-app interact.rs，写库走 connect。

use kb_domain::Id;
use kb_theme::Edges;

use crate::draw::{Point, Prim, Rect, contains};

/// 上一帧悬停的那张卡：谁、画在哪（屏幕矩形）、连接点朝外侧偏移（物理像素，完全落在边框外避免侵占小卡表面）、鼠标离连接点多近算按在上面（物理像素）。
pub struct Anchors {
    pub inst: Id,
    pub rect: Rect,
    pub offset: f32,
    pub hit: f32,
}

/// 连接点圆心相对卡片四边向外推出的距离（物理像素）：2 倍圆点半径，使整颗圆点完整落在卡片矩形之外。
pub fn offset(style: &Edges, dpr: f32) -> f32 {
    style.anchor_radius * 2.0 * dpr
}

/// 矩形四边外侧偏移 `offset` 处的连接点：上、右、下、左。
pub fn points(r: Rect, offset: f32) -> [Point; 4] {
    let (x, y) = ((r[0] + r[2]) / 2.0, (r[1] + r[3]) / 2.0);
    [[x, r[1] - offset], [r[2] + offset, y], [x, r[3] + offset], [r[0] - offset, y]]
}

impl Anchors {
    /// p 在某个连接点的命中范围里：返回离 p 最近的那个（方向下标 0..4，点）。
    /// 落在卡片矩形内部的点击永远归卡片拖动/选中，不被连接点命中圈侵占（单行自由文字等小卡尤其关键）。
    pub fn at_side(&self, p: Point) -> Option<(usize, Point)> {
        if contains(self.rect, p) {
            return None;
        }
        let d = |q: &Point| (q[0] - p[0]).hypot(q[1] - p[1]);
        points(self.rect, self.offset).into_iter().enumerate().filter(|(_, q)| d(q) <= self.hit).min_by(|(_, a), (_, b)| d(a).total_cmp(&d(b)))
    }

    pub fn at(&self, p: Point) -> Option<Point> {
        self.at_side(p).map(|(_, q)| q)
    }
}

/// 四个外置小墨点。
pub fn paint(out: &mut Vec<Prim>, r: Rect, style: &Edges, dpr: f32) {
    let k = style.anchor_radius * dpr;
    for [x, y] in points(r, offset(style, dpr)) {
        out.push(Prim::Fill { rect: [x - k, y - k, x + k, y + k], radius: k, corner: 1.0, color: style.anchor_color.0 });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// P1-11：外置连线锚点的命中圈绝不侵入小卡片内部，同时点在卡片外侧的锚点圆点与外缘热区上都能精准命中。
    #[test]
    fn exterior_anchors_never_swallow_clicks_inside_small_card() {
        let (x0, y0, x1, y1) = (100.0, 200.0, 220.0, 224.0); // 24px 高单行自由文字卡
        let rect = [x0, y0, x1, y1];
        let anchors = Anchors { inst: Id(1), rect, offset: 7.0, hit: 16.0 };
        // 卡片内部（含贴近上下边中点处）一律不命中锚点，确保可正常拖动。
        assert!(anchors.at_side([160.0, 202.0]).is_none());
        assert!(anchors.at_side([160.0, 212.0]).is_none());
        assert!(anchors.at_side([160.0, 222.0]).is_none());
        // 外侧上/右/下/左锚点圆心均精准命中。
        for (side, pt) in points(rect, anchors.offset).into_iter().enumerate() {
            assert_eq!(anchors.at_side(pt).map(|(s, _)| s), Some(side));
        }
    }
}
