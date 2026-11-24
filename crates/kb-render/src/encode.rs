//! 图元 → vello 场景，一种图元一段。

use kb_scene::draw::{Point, Prim, Rect};
use vello::{
    Scene,
    kurbo::{self, Affine, BezPath, Cap, Join, RoundedRect, Stroke},
    peniko::{Color, Fill},
};

use crate::text::TextCache;

pub fn prim(scene: &mut Scene, text: &mut TextCache, p: &Prim) {
    let id = Affine::IDENTITY;
    match p {
        Prim::Fill { rect, radius, color } => scene.fill(Fill::NonZero, id, Color::new(*color), None, &rounded(rect, *radius)),
        Prim::Stroke { rect, radius, color, width } => {
            scene.stroke(&Stroke::new(*width as f64), id, Color::new(*color), None, &rounded(rect, *radius))
        }
        Prim::Line { points, color, width } => {
            let stroke = Stroke::new(*width as f64).with_caps(Cap::Round).with_join(Join::Round);
            scene.stroke(&stroke, id, Color::new(*color), None, &path(std::slice::from_ref(points), false));
        }
        Prim::Poly { rings, color } => scene.fill(Fill::NonZero, id, Color::new(*color), None, &path(rings, true)),
        Prim::Shadow { rect, radius, blur, color } => {
            // 主题里的 blur 按 CSS 的习惯是模糊半径，高斯的标准差取它的一半。
            let r = kurbo::Rect::new(rect[0] as f64, rect[1] as f64, rect[2] as f64, rect[3] as f64);
            scene.draw_blurred_rounded_rect(id, r, Color::new(*color), *radius as f64, *blur as f64 / 2.0)
        }
        Prim::Text(t) => text.draw(scene, t),
        Prim::Clip { rect, radius } => scene.push_clip_layer(Fill::NonZero, id, &rounded(rect, *radius)),
        Prim::Unclip => scene.pop_layer(),
    }
}

fn rounded(r: &Rect, radius: f32) -> RoundedRect {
    RoundedRect::new(r[0] as f64, r[1] as f64, r[2] as f64, r[3] as f64, radius as f64)
}

fn path(rings: &[Vec<Point>], close: bool) -> BezPath {
    let mut b = BezPath::new();
    for ring in rings {
        let mut pts = ring.iter().map(|p| (p[0] as f64, p[1] as f64));
        let Some(first) = pts.next() else { continue };
        b.move_to(first);
        pts.for_each(|p| b.line_to(p));
        if close {
            b.close_path();
        }
    }
    b
}
