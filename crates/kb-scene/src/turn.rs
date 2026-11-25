//! 整张卡微微歪着贴：把一段已经画好的图元绕中心转一个角度（样式 tilt）。
//! 只在 tilt 非 0 的少数贴纸上走（每帧最多几张可见的），数据量和屏幕上的卡片数无关；
//! 命中检测、选中框仍用没转的矩形（歪 2–3 度，误差在边线粗细以内）。

use crate::{
    draw::{Paint, Point, Prim, Rect},
    path,
};

fn turn(p: Point, c: Point, (s, co): (f32, f32)) -> Point {
    let (x, y) = (p[0] - c[0], p[1] - c[1]);
    [c[0] + x * co - y * s, c[1] + x * s + y * co]
}

/// 把 prims 绕 center 转 angle（弧度）。Shadow 和 Clip 只认矩形，不转（歪着贴的卡不带投影）。
pub fn rotate(prims: &mut [Prim], center: Point, angle: f32, dpr: f32) {
    let sc = angle.sin_cos();
    let at = |p: Point| turn(p, center, sc);
    let ring = |r: &[Point]| -> Vec<Point> { r.iter().map(|p| at(*p)).collect() };
    let rect_ring = |r: Rect, radius: f32| path::rect(r, radius).flatten(dpr);
    for p in prims {
        match p {
            Prim::Fill { rect, radius, color } => *p = Prim::Poly { rings: vec![ring(&rect_ring(*rect, *radius))], color: *color },
            Prim::Stroke { rect, radius, color, width } => {
                let mut points = ring(&rect_ring(*rect, *radius));
                points.push(points[0]);
                *p = Prim::Line { points, color: *color, width: *width };
            }
            Prim::Line { points, .. } => *points = ring(points),
            Prim::Poly { rings, .. } => *rings = rings.iter().map(|r| ring(r)).collect(),
            Prim::Area { rings, paint } => {
                *rings = rings.iter().map(|r| ring(r)).collect();
                if let Paint::Radial { center, .. } = paint {
                    *center = at(*center);
                }
            }
            Prim::Text(t) => {
                t.origin = at(t.origin);
                t.turn += angle;
            }
            Prim::Shadow { .. } | Prim::Clip { .. } | Prim::Unclip => {}
        }
    }
}
