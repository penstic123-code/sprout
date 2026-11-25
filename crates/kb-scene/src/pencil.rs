//! 铅笔笔触：把一条标准轮廓画成 1–3 遍细线。每遍有固定的小错位和更淡的颜色，
//! 沿法线有细小抖动，线宽平滑变化，尖角处出头，颗粒乘在透明度上。和实验室 lab/pencil.js 同一个算法、同一个哈希。
//! 偏移、抖动、出头都是屏幕像素；种子取元素 id，所以缩放、拖动时不闪。
//! 圆角矩形的边框（卡片和界面控件共用）入口是 `Pen::border`，任意轮廓是 `Pen::line`：笔触参数全关时就是标准描边。
//! 手绘笔迹按画笔配方画，入口是 `brush`（design/ink.md）。

use kb_theme::Pencil;

use crate::{
    draw::{Color, Paint, Point, Prim, Rect, Tile},
    noise::{hash32, looped, signed, smooth},
    path::{self, Contour, Run},
};

pub struct Pen<'a> {
    pub pencil: &'a Pencil,
    pub color: Color,
    /// 线宽，屏幕像素。
    pub width: f32,
    pub dpr: f32,
    pub seed: u64,
}

impl Pen<'_> {
    /// 圆角矩形的边框。sharp：允许在尖角处出头（圆角形状没有尖角，自然不出头）。
    /// unit：形状的尺寸单位换成屏幕像素的倍数（纹路跟着形状缩放）。
    pub fn border(&self, out: &mut Vec<Prim>, r: Rect, radius: f32, unit: f32, sharp: bool) {
        let anchor = [(r[0] + r[2]) / 2.0, (r[1] + r[3]) / 2.0];
        let over = if sharp { self.pencil.overshoot } else { 0.0 };
        self.trace(out, &path::rect(r, radius), unit, [0.0, 0.0], 0, anchor, over);
    }

    /// 任意轮廓。dash 是 [实, 空]（尺寸单位），sub 区分同一元素里的不同线条，anchor 是颗粒纹理的原点。
    pub fn line(&self, out: &mut Vec<Prim>, c: &Contour, unit: f32, dash: [f32; 2], sub: u32, anchor: Point) {
        self.trace(out, c, unit, dash, sub, anchor, self.pencil.overshoot);
    }

    #[allow(clippy::too_many_arguments)]
    fn trace(&self, out: &mut Vec<Prim>, c: &Contour, unit: f32, dash: [f32; 2], sub: u32, anchor: Point, over: f32) {
        if self.width <= 0.05 || self.color[3] <= 0.0 {
            return;
        }
        let pc = self.pencil;
        let step = pc.step * self.dpr;
        if pc.is_clean() {
            for run in path::dash(path::sample(c, step, unit, 0.0), dash) {
                let mut points: Vec<Point> = run.pts.iter().map(|q| q.p).collect();
                if run.closed {
                    points.push(points[0]);
                }
                out.push(Prim::Line { points, color: self.color, width: self.width });
            }
            return;
        }
        let runs = path::dash(path::sample(c, step, unit, over * self.dpr), dash);
        let base = (self.seed as u32).wrapping_mul(31).wrapping_add(sub.wrapping_mul(977));
        for (i, run) in runs.iter().enumerate() {
            self.stroke(out, run, hash32(base.wrapping_add(i as u32)), anchor);
        }
    }

    /// 一条取样线画成每遍一个实心带状多边形。
    fn stroke(&self, out: &mut Vec<Prim>, run: &Run, seed: u32, anchor: Point) {
        let pc = self.pencil;
        let d = self.dpr;
        for pass in 0..pc.passes.round().max(1.0) as u32 {
            let ps = hash32(seed ^ hash32(pass));
            // 第一遍在原位，后面几遍各自错开一点。
            let shift = if pass == 0 { [0.0, 0.0] } else { [signed(ps), signed(ps.wrapping_add(1))].map(|v| v * pc.offset * d) };
            let wave = |k: u32, s: f32, wl: f32| {
                let x = s / wl.max(1e-6);
                if run.closed { looped(ps.wrapping_add(k), x, run.len / wl.max(1e-6)) } else { smooth(ps.wrapping_add(k), x) }
            };
            let edge = |side: f32| -> Vec<Point> {
                run.pts
                    .iter()
                    .map(|q| {
                        let j = wave(2, q.s, pc.jitter_wavelength) * pc.jitter * d;
                        let hw = self.width / 2.0 * (1.0 + pc.width_var * wave(3, q.s, pc.width_wavelength));
                        let o = j + side * hw;
                        [q.p[0] + shift[0] + q.n[0] * o, q.p[1] + shift[1] + q.n[1] * o]
                    })
                    .collect()
            };
            let (outer, mut inner) = (edge(1.0), edge(-1.0));
            inner.reverse();
            // 闭合线：内圈反向，非零规则下中间是空的。
            let rings = if run.closed { vec![outer, inner] } else { vec![outer.into_iter().chain(inner).collect()] };
            let mut color = self.color;
            color[3] *= pc.fade.powi(pass as i32);
            out.push(if pc.grain > 0.0 {
                Prim::Area { rings, paint: Paint::Tile { tile: Tile::Grain(pc.grain), color, anchor, scale: d } }
            } else {
                Prim::Poly { rings, color }
            });
        }
    }
}

/// 一份画笔配方（主题 [brush.<名>]）画一条已经细分好的线：line 是屏幕坐标 [x, y, 压力]，scale 是世界单位换屏幕像素。
/// 每遍一条带子：后几遍错开 spread、淡 fade，沿法线抖动 jitter，粗细随压力和 width_var 变；有颗粒就铺 Grain。
/// 虚线按世界单位切段。这里是画笔变成图元的唯一地方（手画、AI 画、贴纸都走它）。
pub fn brush(out: &mut Vec<Prim>, line: &[[f64; 3]], b: &kb_theme::Brush, color: Color, scale: f32, dpr: f32, seed: u64) {
    if line.len() < 2 || b.width <= 0.0 || color[3] <= 0.0 {
        return;
    }
    let pts: Vec<Point> = line.iter().map(|p| [p[0] as f32, p[1] as f32]).collect();
    let mut s = vec![0.0f32; pts.len()];
    for i in 1..pts.len() {
        s[i] = s[i - 1] + (pts[i][0] - pts[i - 1][0]).hypot(pts[i][1] - pts[i - 1][1]);
    }
    // 虚线：按弧长切成 [起, 止) 下标段；实线只有一段。
    let runs: Vec<(usize, usize)> = if b.dash[0] > 0.0 && b.dash[1] > 0.0 {
        let period = (b.dash[0] + b.dash[1]) * scale;
        let on = |v: f32| v.rem_euclid(period) < b.dash[0] * scale;
        let mut runs = Vec::new();
        let mut start = None;
        for i in 0..pts.len() {
            match (on(s[i]), start) {
                (true, None) => start = Some(i),
                (false, Some(a)) => {
                    runs.push((a, i));
                    start = None;
                }
                _ => {}
            }
        }
        if let Some(a) = start {
            runs.push((a, pts.len() - 1));
        }
        runs
    } else {
        vec![(0, pts.len() - 1)]
    };
    let base = (seed as u32).wrapping_mul(31);
    for (k, &(a, z)) in runs.iter().enumerate() {
        if z <= a {
            continue;
        }
        let run_seed = hash32(base.wrapping_add(k as u32));
        for pass in 0..b.passes.round().max(1.0) as u32 {
            let ps = hash32(run_seed ^ hash32(pass));
            let shift = if pass == 0 { [0.0, 0.0] } else { [signed(ps), signed(ps.wrapping_add(1))].map(|v| v * b.spread * dpr) };
            let normal = |i: usize| {
                let (p, q) = (pts[i.saturating_sub(1).max(a)], pts[(i + 1).min(z)]);
                let (dx, dy) = (q[0] - p[0], q[1] - p[1]);
                let l = dx.hypot(dy).max(1e-6);
                [-dy / l, dx / l]
            };
            let half = |i: usize| {
                let press = 1.0 - b.pressure * (1.0 - (line[i][2] as f32).clamp(0.0, 1.0));
                b.width * scale / 2.0 * press * (1.0 + b.width_var * smooth(ps.wrapping_add(3), s[i] / b.width_wavelength.max(1e-6)))
            };
            let side = |i: usize, sd: f32| {
                let n = normal(i);
                let o = smooth(ps.wrapping_add(2), s[i] / b.jitter_wavelength.max(1e-6)) * b.jitter * dpr + sd * half(i);
                [pts[i][0] + shift[0] + n[0] * o, pts[i][1] + shift[1] + n[1] * o]
            };
            let cap = |i: usize, dir: f32| -> Vec<Point> {
                if b.cap == kb_theme::Cap::Flat {
                    return Vec::new();
                }
                let (n, w) = (normal(i).map(|v| v * dir), half(i));
                let c = [pts[i][0] + shift[0], pts[i][1] + shift[1]];
                let a0 = n[1].atan2(n[0]);
                (1..8).map(|t| a0 - std::f32::consts::PI * t as f32 / 8.0).map(|t| [c[0] + w * t.cos(), c[1] + w * t.sin()]).collect()
            };
            let mut ring: Vec<Point> = (a..=z).map(|i| side(i, 1.0)).collect();
            ring.extend(cap(z, 1.0));
            ring.extend((a..=z).rev().map(|i| side(i, -1.0)));
            ring.extend(cap(a, -1.0));
            let mut c = color;
            c[3] *= b.fade.powi(pass as i32);
            out.push(if b.grain > 0.0 {
                Prim::Area { rings: vec![ring], paint: Paint::Tile { tile: Tile::Grain(b.grain), color: c, anchor: pts[a], scale: dpr } }
            } else {
                Prim::Poly { rings: vec![ring], color: c }
            });
        }
    }
}
