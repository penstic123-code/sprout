//! 图元 → vello 场景，一种图元一段。

use kb_scene::draw::{Fit, Paint, Point, Prim, Rect};
use vello::{
    Scene,
    kurbo::{self, Affine, BezPath, Cap, Join, RoundedRect, Stroke},
    peniko::{Color, Fill, Gradient},
};

use crate::{images::Images, text::TextCache, tiles::Tiles};

/// turns 是 Turn/Unturn 叠起来的变换栈（空 = 不转）；每个图元按栈顶的变换画，图元本身不改。
/// images 是 None（没接知识库的渲染器：基准、控件图库）时不画位图。
pub fn prim(scene: &mut Scene, text: &mut TextCache, tiles: &mut Tiles, images: Option<&mut Images>, turns: &mut Vec<Affine>, p: &Prim) {
    let id = turns.last().copied().unwrap_or(Affine::IDENTITY);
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
        Prim::Area { rings, paint } => {
            let shape = path(rings, true);
            match paint {
                Paint::Solid(c) => scene.fill(Fill::NonZero, id, Color::new(*c), None, &shape),
                Paint::Radial { center, radius, stops } => {
                    let g = Gradient::new_radial((center[0] as f64, center[1] as f64), *radius)
                        .with_stops(stops.map(|(t, c)| (t, Color::new(c))));
                    scene.fill(Fill::NonZero, id, &g, None, &shape)
                }
                Paint::Tile { tile, color, anchor, scale } => {
                    let brush = Affine::translate((anchor[0] as f64, anchor[1] as f64)) * Affine::scale(*scale as f64);
                    scene.fill(Fill::NonZero, id, &tiles.get(*tile, *color).clone().with_alpha(color[3]), Some(brush), &shape)
                }
            }
        }
        Prim::Shadow { rect, radius, blur, color } => {
            // 主题里的 blur 按 CSS 的习惯是模糊半径，高斯的标准差取它的一半。
            let r = kurbo::Rect::new(rect[0] as f64, rect[1] as f64, rect[2] as f64, rect[3] as f64);
            scene.draw_blurred_rounded_rect(id, r, Color::new(*color), *radius as f64, *blur as f64 / 2.0)
        }
        Prim::Text(t) => text.draw(scene, t, id),
        Prim::Image { rect, src, fit, alpha } => {
            let (w, h) = (rect[2] - rect[0], rect[3] - rect[1]);
            let Some(brush) = images.and_then(|i| i.get(src, [w, h])) else { return };
            let (iw, ih) = (brush.image.width as f32, brush.image.height as f32);
            let k = match fit {
                Fit::Cover => (w / iw).max(h / ih),
                Fit::Contain => (w / iw).min(h / ih),
            };
            let (x, y) = (rect[0] + (w - iw * k) / 2.0, rect[1] + (h - ih * k) / 2.0);
            // 画的范围 = rect 和摆好的图的交集：铺满时就是 rect（多出的裁掉），放进时就是图本身。
            let shape = kurbo::Rect::new(rect[0].max(x) as f64, rect[1].max(y) as f64, rect[2].min(x + iw * k) as f64, rect[3].min(y + ih * k) as f64);
            let at = Affine::translate((x as f64, y as f64)) * Affine::scale(k as f64);
            scene.fill(Fill::NonZero, id, &brush.with_alpha(*alpha), Some(at), &shape)
        }
        Prim::Clip { rect, radius } => scene.push_clip_layer(Fill::NonZero, id, &rounded(rect, *radius)),
        Prim::Unclip => scene.pop_layer(),
        Prim::Turn { center, angle } => turns.push(id * Affine::rotate_about(*angle as f64, kurbo::Point::new(center[0] as f64, center[1] as f64))),
        Prim::Unturn => {
            turns.pop();
        }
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
