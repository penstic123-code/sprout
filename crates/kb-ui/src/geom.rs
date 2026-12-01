//! 矩形的几个小运算。矩形是 [x0, y0, x1, y1]，屏幕物理像素。

use kb_scene::draw::{Paint, Point, Prim};

pub use kb_scene::draw::{Rect, centre, contains, height, inset, intersect, norm, overlaps, width};

/// 宽 width 里放得下几列（每格宽 cell、格间 gap），至少一列。网格几列只在这一处算。
pub fn grid(width: f32, cell: f32, gap: f32) -> usize {
    (((width + gap) / (cell + gap)).floor() as usize).max(1)
}

/// 浮层矩形（大小 size）：左上先放在锚 at 的右下，右边 / 下边放不下就翻到另一侧，再夹进 area。
/// 水平只用 at[0]（翻的那一侧）和 at[2]（先放的那一侧）：点锚或普通框照常；下拉菜单传 [触发器右, 上, 触发器左, 下]，就是左对齐、放不下改右对齐。
/// 全程序的浮层摆位只有这一条。
pub fn place(at: Rect, size: [f32; 2], area: Rect) -> Rect {
    let x = if at[2] + size[0] <= area[2] { at[2] } else { (at[0] - size[0]).max(area[0]) };
    let y = if at[3] + size[1] <= area[3] { at[3] } else { (at[1] - size[1]).max(area[1]) };
    [x, y, x + size[0], y + size[1]]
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
