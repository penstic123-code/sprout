//! 矩形的几个小运算。矩形是 [x0, y0, x1, y1]，屏幕物理像素。

use kb_scene::draw::Point;

pub use kb_scene::draw::Rect;

pub fn contains(r: Rect, p: Point) -> bool {
    p[0] >= r[0] && p[0] < r[2] && p[1] >= r[1] && p[1] < r[3]
}

pub fn width(r: Rect) -> f32 {
    r[2] - r[0]
}

pub fn height(r: Rect) -> f32 {
    r[3] - r[1]
}

pub fn center(r: Rect) -> Point {
    [(r[0] + r[2]) / 2.0, (r[1] + r[3]) / 2.0]
}

pub fn intersect(a: Rect, b: Rect) -> Rect {
    [a[0].max(b[0]), a[1].max(b[1]), a[2].min(b[2]), a[3].min(b[3])]
}

pub fn inset(r: Rect, d: f32) -> Rect {
    [r[0] + d, r[1] + d, r[2] - d, r[3] - d]
}
