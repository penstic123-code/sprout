//! 一条笔迹 → 图元（design/ink.md）。控制点先换成屏幕坐标，再用 Catmull-Rom 按屏幕长度细分（放大不出折角），
//! 然后交给 pencil.rs 的 `brush` 按画笔配方画。这里只管：取哪份配方、什么颜色、箭头头、手写字、贴纸的单位框怎么摆。

use kb_domain::Stroke;
use kb_theme::{Brush, Deco, Rgba, Theme};

use crate::{
    draw::{Align, Color, Paint, Point, Prim, Text, Tile},
    ink::fit,
    pencil,
    viewport::Viewport,
};

/// 画笔配方；名字不认识（旧数据、主题改过）就用 pen。
pub fn brush<'t>(theme: &'t Theme, name: &str) -> &'t Brush {
    theme.brush.get(name).or_else(|| theme.brush.get("pen")).expect("主题校验过 pen 一定在")
}

/// 笔迹的颜色：色板名取它的线色，"#rrggbb" 原样；"ink"、不写或认不出就是 fallback（画笔或贴纸自己的颜色）。
/// 工具条的样条、调色板的色格也按它解（kb-app ink_pop.rs），所以笔迹和小纸上的颜色只有这一条规则。
pub fn ink(theme: &Theme, name: Option<&str>, fallback: Rgba) -> Rgba {
    name.and_then(|n| theme.family(n).and_then(|p| p.get("line")).or_else(|| n.starts_with('#').then(|| Rgba::parse(n)).flatten())).unwrap_or(fallback)
}

fn color(theme: &Theme, name: Option<&str>, fallback: Rgba, alpha: f32) -> Color {
    ink(theme, name, fallback).alpha(alpha)
}

/// 这条笔迹在屏幕上的曲线（控制点换成屏幕坐标，再按屏幕长度细分，放大不出折角）；贴纸不是线，None。
/// 画（`draw`）和选中光晕（`halo`）共用这一份，调用方每条笔迹只算一次。
pub fn line(theme: &Theme, view: &Viewport, s: &Stroke, pts: &[[f64; 3]]) -> Option<Vec<[f64; 3]>> {
    if s.deco.as_deref().and_then(|n| theme.deco.get(n)).is_some() {
        return None;
    }
    let screen: Vec<[f64; 3]> = pts.iter().map(|p| { let q = view.to_screen([p[0], p[1]]); [q[0], q[1], p[2]] }).collect();
    Some(fit::curve(&screen, (theme.pencil.step * view.dpr as f32) as f64))
}

/// 画一条笔迹（`line` 现算一次再 `draw`；导出和正在画的那一笔走这个）。
#[allow(clippy::too_many_arguments)]
pub fn stroke(out: &mut Vec<Prim>, s: &Stroke, pts: &[[f64; 3]], theme: &Theme, view: &Viewport, k: f64, fade: f32, surface: Option<Rgba>) {
    draw(out, s, pts, line(theme, view, s, pts).as_deref(), theme, view, k, fade, surface);
}

/// pts 是笔迹现在该在的位置（跟着卡走之后），当前空间的坐标；line 是它的屏幕曲线（`line`，None = 贴纸）；k 是笔迹所在空间一个单位在当前空间多大（框里缩小，线宽、箭头、字跟着缩）。fade：整体透明度倍数（橡皮擦擦过还没松手的笔迹变淡）。
/// surface：笔迹所在面的墨色（深色材质的粉笔白，SurfaceStyle.chalk）；没挑颜色的笔迹用它代替画笔自己的颜色，贴纸不受影响。
#[allow(clippy::too_many_arguments)]
pub fn draw(out: &mut Vec<Prim>, s: &Stroke, pts: &[[f64; 3]], line: Option<&[[f64; 3]]>, theme: &Theme, view: &Viewport, k: f64, fade: f32, surface: Option<Rgba>) {
    let Some(line) = line else {
        if let Some(d) = s.deco.as_deref().and_then(|n| theme.deco.get(n))
            && pts.len() >= 2
        {
            // 屏幕换算是平移 + 等比缩放：两个端点先换到屏上，单位框在屏上摆，和在白板上摆再换算是同一个结果。
            let ends = [0, 1].map(|i| view.to_screen([pts[i][0], pts[i][1]]).map(|v| v as f32));
            sticker(out, d, theme, s.color.as_deref(), ends, (view.scale() * k) as f32, view.dpr as f32, s.id.seed(), fade);
        }
        return;
    };
    // 这条笔迹的粗细倍数：拷一份配方改 width（Brush 是 Copy，不分配），箭头头也跟着粗细走。
    let base = brush(theme, &s.tool);
    let b = &Brush { width: base.width * s.size.unwrap_or(1.0), ..*base };
    let c = color(theme, s.color.as_deref(), surface.unwrap_or(b.color), b.alpha * s.alpha.unwrap_or(1.0) * fade);
    let (scale, dpr) = ((view.scale() * k) as f32, view.dpr as f32);
    // 远看笔迹留在原处，只是不细过 [stroke] thin：细成发丝的一笔读不出是笔迹（箭头头、手写字照原比例）。
    pencil::brush(out, line, b, c, scale.max(theme.stroke.thin * dpr / b.width), dpr, s.id.seed());
    if line.len() < 2 {
        return;
    }
    let end = line[line.len() - 1];
    if s.arrow {
        // 箭头头顺着末端一小段的方向：往回找离末端够远的点，抖动的最后几个点不影响方向。
        let head = theme.stroke.arrow * b.width.sqrt() * scale;
        let back = line.iter().rev().find(|p| (p[0] - end[0]).hypot(p[1] - end[1]) >= head as f64).unwrap_or(&line[0]);
        let ang = (end[1] - back[1]).atan2(end[0] - back[0]) as f32;
        let tip = [end[0] as f32, end[1] as f32];
        let barb = |da: f32| [tip[0] - head * (ang + da).cos(), tip[1] - head * (ang + da).sin()];
        let v: Vec<[f64; 3]> = [barb(theme.stroke.barb), tip, barb(-theme.stroke.barb)].iter().map(|p| [p[0] as f64, p[1] as f64, 1.0]).collect();
        pencil::brush(out, &v, b, c, scale, dpr, s.id.seed() ^ 1);
    }
    if let Some(text) = s.label.as_deref().filter(|t| !t.is_empty()) {
        let size = theme.stroke.label * scale;
        out.push(Prim::Text(Text {
            text: text.into(),
            font: theme.stroke.label_font.clone(),
            origin: [end[0] as f32 + size * theme.stroke.label_at[0], end[1] as f32 + size * theme.stroke.label_at[1]],
            size,
            weight: theme.stroke.label_weight,
            line_height: theme.stroke.label_line_height,
            max_width: size * theme.stroke.label_width,
            max_lines: theme.stroke.label_lines.round() as u32,
            align: Align::Start,
            color: c,
            scale: 1.0,
            stroke: 0.0,
            // 字距按设计字号（缩放 1 时）取 [type] 的档，和别处的字一样。
            tracking: theme.type_rule.tracking(theme.stroke.label),
            spans: Vec::new(),
        }));
    }
}

/// 选中光晕：笔画的路径，一层比一层宽、整条光晕色按层数分摊透明度，叠出柔边；调用方画在笔画下面。贴纸不画（它自己是一块形状）。
/// 参数同 `draw`（line 是笔画的屏幕曲线，调用方已算好）；`Line` 是圆头圆角，光晕跟笔画的头尾、拐角一样圆。
pub fn halo(out: &mut Vec<Prim>, s: &Stroke, line: &[[f64; 3]], theme: &Theme, view: &Viewport, k: f64, fade: f32) {
    let h = &theme.stroke.halo;
    let n = h.layers.round() as u32;
    if line.len() < 2 || n == 0 || h.color.0[3] * fade <= 0.0 {
        return;
    }
    let base = brush(theme, &s.tool);
    let (scale, dpr) = ((view.scale() * k) as f32, view.dpr as f32);
    let core = (base.width * s.size.unwrap_or(1.0) * scale).max(theme.stroke.thin * dpr);
    let mut points: Vec<Point> = line.iter().map(|p| [p[0] as f32, p[1] as f32]).collect();
    let color = h.color.alpha(fade / n as f32);
    // 最后一层把点交出去，不多拷一份。
    for i in 0..n {
        let width = core + 2.0 * h.reach * dpr * (n - i) as f32 / n as f32;
        let points = if i + 1 == n { std::mem::take(&mut points) } else { points.clone() };
        out.push(Prim::Line { points, color, width });
    }
}

/// 贴纸：单位框（x 沿 ends[0]→ends[1]，y 垂直、乘 aspect；端点是屏上坐标）里的形状，先铺底再用画笔描。
/// 手绘的贴纸（上面 `stroke`）和皮肤的功能记号（skins/mark.rs）都走这一个画法。color：选的颜色（色板名、自选色或 "ink"），None 用贴纸自己的；
/// scale：画笔线宽的倍数（一个白板单位在屏上多大）。
#[allow(clippy::too_many_arguments)]
pub fn sticker(out: &mut Vec<Prim>, d: &Deco, theme: &Theme, color_of: Option<&str>, ends: [Point; 2], scale: f32, dpr: f32, seed: u64, fade: f32) {
    sticker_limited(out, d, theme, color_of, ends, scale, dpr, seed, fade, None);
}

/// 同 `sticker`，`max_shapes` 限制最多画前几块平涂色块（传送门远看小于 `[lod] flat` 时只画白边 + 主体剪影两块）。
#[allow(clippy::too_many_arguments)]
pub fn sticker_limited(out: &mut Vec<Prim>, d: &Deco, theme: &Theme, color_of: Option<&str>, ends: [Point; 2], scale: f32, dpr: f32, seed: u64, fade: f32, max_shapes: Option<usize>) {
    let b = brush(theme, &d.brush);
    // 视觉语言：颜色只在墨线里面。有底的贴纸墨线描边、选的颜色（或贴纸自带的色板）平涂成那一家的淡底（@soft）；
    // 只有线的贴纸才把选的颜色给线。
    let chosen = if d.fills.is_empty() { color_of } else { None };
    let line_c = color(theme, chosen, b.color, b.alpha.max(theme.stroke.deco_alpha_min) * fade);
    let tint = |n: Option<&str>| n.and_then(|n| theme.family(n));
    let fill = tint(color_of).or_else(|| tint(d.palette.as_deref())).and_then(|p| p.get("soft")).or(d.fill);
    let [p0, p1] = ends;
    let (ax, ay) = (p1[0] - p0[0], p1[1] - p0[1]);
    let asp = d.aspect;
    let at = |u: [f32; 2]| {
        let (x, y) = (u[0], u[1] * asp);
        [(p0[0] + ax * x - ay * y) as f64, (p0[1] + ay * x + ax * y) as f64, 1.0]
    };
    let step = (theme.pencil.step * dpr) as f64;
    for (i, f) in d.fills.iter().enumerate() {
        let ring: Vec<[f64; 3]> = f.iter().map(|u| at(*u)).collect();
        if let Some(fc) = fill {
            let poly: Vec<Point> = ring.iter().map(|p| [p[0] as f32, p[1] as f32]).collect();
            let color = fc.alpha(fade);
            out.push(if b.grain > 0.0 {
                Prim::Area { rings: vec![poly.clone()], paint: Paint::Tile { tile: Tile::Grain(b.grain), color, anchor: poly[0], scale: dpr } }
            } else {
                Prim::Poly { rings: vec![poly], color }
            });
        }
        if d.outline {
            pencil::brush(out, &fit::curve(&ring, step), b, line_c, scale, dpr, seed.wrapping_add(i as u64));
        }
    }
    // 平涂的色块：一块一种颜色，色板那一档按用户选的颜色（色板名或自选色），没选按贴纸自己的 palette。
    let family = color_of.filter(|c| *c != "ink").or(d.palette.as_deref());
    // 圆的半径按横轴在屏上的长度算。
    let len = ax.hypot(ay);
    let limit = max_shapes.unwrap_or(d.shapes.len());
    for sh in d.shapes.iter().take(limit) {
        let color = theme.color(&sh.color, family).alpha(sh.alpha * fade);
        let mut rings: Vec<Vec<Point>> = sh.rings.iter().map(|r| r.iter().map(|u| { let p = at(*u); [p[0] as f32, p[1] as f32] }).collect()).collect();
        rings.extend(sh.dots.iter().map(|&[x, y, r]| {
            let c = at([x, y]);
            let r = r * len;
            let n = theme.stroke.dot_sides as usize;
            (0..n).map(|i| { let t = i as f32 / n as f32 * std::f32::consts::TAU; [c[0] as f32 + r * t.cos(), c[1] as f32 + r * t.sin()] }).collect()
        }));
        for ring in rings {
            out.push(Prim::Poly { rings: vec![ring], color });
        }
    }
    if max_shapes.is_none() {
        for (i, l) in d.lines.iter().enumerate() {
            let pts: Vec<[f64; 3]> = l.iter().map(|u| at(*u)).collect();
            pencil::brush(out, &fit::curve(&pts, step), b, line_c, scale, dpr, seed.wrapping_add(100 + i as u64));
        }
    }
}
