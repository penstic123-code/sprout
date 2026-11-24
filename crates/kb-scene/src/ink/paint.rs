//! 一条笔迹 → 图元。控制点先换成屏幕坐标，再用 Catmull-Rom 按屏幕长度细分（放大不出折角）。
//! 干净线条：画成一条带圆头的实心带子，粗细跟着压力变；荧光笔整条一个多边形，叠在一起的地方不加深。
//! 铅笔风格（[pencil] 不是干净线条）：画笔走铅笔笔触（pencil.rs），荧光笔铺颗粒。颜色、粗细、透明度都来自 [stroke.*]。

use std::f32::consts::PI;

use kb_domain::Tool;
use kb_theme::{Ink, Theme};

use crate::{
    draw::{Color, Paint, Point, Prim, Tile},
    ink::fit,
    path,
    pencil::Pen,
    viewport::Viewport,
};

/// fade：整体透明度倍数（橡皮擦擦过还没松手的笔迹变淡）。
pub fn stroke(out: &mut Vec<Prim>, pts: &[[f64; 3]], tool: Tool, theme: &Theme, view: &Viewport, seed: u64, fade: f32) {
    let ink = theme.stroke.ink(tool.key());
    let (scale, dpr) = (view.scale() as f32, view.dpr as f32);
    let screen: Vec<[f64; 3]> = pts.iter().map(|p| {
        let s = view.to_screen([p[0], p[1]]);
        [s[0], s[1], p[2]]
    }).collect();
    let line = fit::curve(&screen, (theme.pencil.step * dpr) as f64);
    if line.len() < 2 {
        return;
    }
    let [r, g, b, a] = ink.color.0;
    let color: Color = [r, g, b, a * ink.alpha * fade];
    let width = ink.width * scale;
    let pencil = !theme.pencil.is_clean();
    if pencil && tool == Tool::Pen {
        let flat: Vec<Point> = line.iter().map(|p| [p[0] as f32, p[1] as f32]).collect();
        let avg = line.iter().map(|p| half(ink, p[2] as f32)).sum::<f32>() / line.len() as f32 * 2.0;
        let anchor = flat[0];
        Pen { pencil: &theme.pencil, color, width: width * avg, dpr, seed }.line(out, &path::polyline(&flat, false), scale, [0.0, 0.0], 0, anchor);
        return;
    }
    let ring = ribbon(&line, |p| width * half(ink, p));
    out.push(if pencil {
        Prim::Area { rings: vec![ring], paint: Paint::Tile { tile: Tile::Grain(theme.pencil.grain), color, anchor: [0.0, 0.0], scale: dpr } }
    } else {
        Prim::Poly { rings: vec![ring], color }
    });
}

/// 压力 p 时的半宽（占满宽的比例）。
fn half(ink: &Ink, p: f32) -> f32 {
    0.5 * (1.0 - ink.pressure * (1.0 - p.clamp(0.0, 1.0)))
}

/// 一条线 → 带子的轮廓：左边一路过去，末端半圆，右边一路回来，起点半圆。
fn ribbon(line: &[[f64; 3]], hw: impl Fn(f32) -> f32) -> Vec<Point> {
    let n = line.len();
    let p = |i: usize| [line[i][0] as f32, line[i][1] as f32];
    let normal = |i: usize| {
        let (a, b) = (p(i.saturating_sub(1)), p((i + 1).min(n - 1)));
        let (dx, dy) = (b[0] - a[0], b[1] - a[1]);
        let l = dx.hypot(dy).max(1e-6);
        [-dy / l, dx / l]
    };
    let side = |i: usize, s: f32| {
        let (q, nn, w) = (p(i), normal(i), hw(line[i][2] as f32) * s);
        [q[0] + nn[0] * w, q[1] + nn[1] * w]
    };
    let cap = |i: usize, from: [f32; 2]| -> Vec<Point> {
        let (q, w) = (p(i), hw(line[i][2] as f32));
        let a0 = from[1].atan2(from[0]);
        (1..8).map(|k| a0 - PI * k as f32 / 8.0).map(|a| [q[0] + w * a.cos(), q[1] + w * a.sin()]).collect()
    };
    let mut ring: Vec<Point> = (0..n).map(|i| side(i, 1.0)).collect();
    ring.extend(cap(n - 1, normal(n - 1)));
    ring.extend((0..n).rev().map(|i| side(i, -1.0)));
    let back = normal(0).map(|v| -v);
    ring.extend(cap(0, back));
    ring
}
