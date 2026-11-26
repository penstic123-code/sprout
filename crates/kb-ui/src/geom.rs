//! 矩形的几个小运算。矩形是 [x0, y0, x1, y1]，屏幕物理像素。

use kb_scene::draw::{Paint, Point, Prim};

pub use kb_scene::draw::Rect;

pub fn contains(r: Rect, p: Point) -> bool {
    p[0] >= r[0] && p[0] < r[2] && p[1] >= r[1] && p[1] < r[3]
}

/// 两个矩形有没有叠在一起（只碰边不算）。
pub fn overlap(a: Rect, b: Rect) -> bool {
    a[0] < b[2] && a[2] > b[0] && a[1] < b[3] && a[3] > b[1]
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

/// 一份按原点 (0, 0) 画好的图元整体挪到 d（嵌进界面的白板预览用）。
pub fn offset(p: &Prim, d: Point) -> Prim {
    let r = |r: &Rect| [r[0] + d[0], r[1] + d[1], r[2] + d[0], r[3] + d[1]];
    let pts = |v: &[Point]| v.iter().map(|p| [p[0] + d[0], p[1] + d[1]]).collect();
    match p {
        Prim::Fill { rect, radius, corner, color } => Prim::Fill { rect: r(rect), radius: *radius, corner: *corner, color: *color },
        Prim::Stroke { rect, radius, corner, color, width, dash } => Prim::Stroke { rect: r(rect), radius: *radius, corner: *corner, color: *color, width: *width, dash: *dash },
        Prim::Line { points, color, width } => Prim::Line { points: pts(points), color: *color, width: *width },
        Prim::Poly { rings, color } => Prim::Poly { rings: rings.iter().map(|g| pts(g)).collect(), color: *color },
        Prim::Area { rings, paint } => {
            // 填充里带位置的（径向渐变的中心、底纹的锚点）跟着一起挪，纹路不错开。
            let paint = match paint {
                Paint::Radial { center, radius, stops } => Paint::Radial { center: [center[0] + d[0], center[1] + d[1]], radius: *radius, stops: *stops },
                Paint::Linear { from, to, stops } => Paint::Linear { from: [from[0] + d[0], from[1] + d[1]], to: [to[0] + d[0], to[1] + d[1]], stops: *stops },
                Paint::Tile { tile, color, anchor, scale } => Paint::Tile { tile: *tile, color: *color, anchor: [anchor[0] + d[0], anchor[1] + d[1]], scale: *scale },
                other => other.clone(),
            };
            Prim::Area { rings: rings.iter().map(|g| pts(g)).collect(), paint }
        }
        Prim::Shadow { rect, radius, blur, color } => Prim::Shadow { rect: r(rect), radius: *radius, blur: *blur, color: *color },
        Prim::Text(t) => {
            let mut t = t.clone();
            t.origin = [t.origin[0] + d[0], t.origin[1] + d[1]];
            Prim::Text(t)
        }
        Prim::Image { rect, src, alpha } => Prim::Image { rect: r(rect), src: src.clone(), alpha: *alpha },
        Prim::Clip { rect, radius, corner } => Prim::Clip { rect: r(rect), radius: *radius, corner: *corner },
        Prim::Unclip => Prim::Unclip,
        Prim::Turn { center, angle } => Prim::Turn { center: [center[0] + d[0], center[1] + d[1]], angle: *angle },
        Prim::Unturn => Prim::Unturn,
        // 组里的图元整体挪了 d：新变换 = 先挪回去、原变换、再挪过来（clip 在变换前，跟着内容挪）。
        Prim::Layer { clip, alpha, transform: [a, b, c, e, f, g] } => {
            let t = [*a, *b, *c, *e, f + d[0] - (a * d[0] + c * d[1]), g + d[1] - (b * d[0] + e * d[1])];
            Prim::Layer { clip: r(clip), alpha: *alpha, transform: t }
        }
        Prim::Unlayer => Prim::Unlayer,
    }
}
