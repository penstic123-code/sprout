//! 铅笔笔触：把一条标准轮廓画成 1–3 遍细线。每遍有固定的小错位和更淡的颜色，
//! 沿法线有细小抖动，线宽平滑变化，尖角处出头，颗粒乘在透明度上。和实验室 lab/archive/old-canvas/pencil.js 同一个算法、同一个哈希。
//! 偏移、抖动、出头都是屏幕像素；种子取元素 id，所以缩放、拖动时不闪。
//! 圆角矩形的边框（卡片和界面控件共用）入口是 `Pen::border`，任意轮廓是 `Pen::line`：笔触参数全关时就是标准描边。
//! 手绘笔迹按画笔配方画，入口是 `brush`（design/ink.md）；工具条里每种画笔的样条走 `sample`。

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
    /// dash 是 [实, 空]（尺寸单位），[0, 0] 是实线。
    /// 干净的笔直接出一个圆角矩形描边图元（虚线也是这一个）：不采样路径，每帧不分配（远看一屏的纸边都走这里，
    /// 草稿纸叠的虚线纸边以前每段一条折线，进框时一屏几千条）。
    pub fn border(&self, out: &mut Vec<Prim>, r: Rect, radius: f32, unit: f32, sharp: bool, dash: [f32; 2]) {
        if self.pencil.is_clean() {
            if self.width > 0.05 && self.color[3] > 0.0 {
                out.push(Prim::Stroke { rect: r, radius, corner: 1.0, color: self.color, width: self.width, dash: dash.map(|v| v * unit) });
            }
            return;
        }
        let anchor = [(r[0] + r[2]) / 2.0, (r[1] + r[3]) / 2.0];
        // 虚线一段一段是开放的线，手绘时照常出头（和 line 一样）。
        let over = if sharp || dash[0] + dash[1] > 0.0 { self.pencil.overshoot } else { 0.0 };
        self.trace(out, &path::rect(r, radius), unit, dash, 0, anchor, over);
    }

    /// 任意轮廓。dash 是 [实, 空]（尺寸单位），sub 区分同一元素里的不同线条，anchor 是颗粒纹理的原点。
    pub fn line(&self, out: &mut Vec<Prim>, c: &Contour, unit: f32, dash: [f32; 2], sub: u32, anchor: Point) {
        self.trace(out, c, unit, dash, sub, anchor, self.pencil.overshoot);
    }

    /// 一笔画出一条任意轮廓：不在尖角处断开（小图标里的折线、箭头），闭合的收笔越过起点。
    pub fn stroke_path(&self, out: &mut Vec<Prim>, c: &Contour, unit: f32, sub: u32, anchor: Point) {
        self.trace(out, c, unit, [0.0, 0.0], sub, anchor, 0.0);
    }

    #[allow(clippy::too_many_arguments)]
    fn trace(&self, out: &mut Vec<Prim>, c: &Contour, unit: f32, dash: [f32; 2], sub: u32, anchor: Point, over: f32) {
        if self.width <= 0.05 || self.color[3] <= 0.0 {
            return;
        }
        let pc = self.pencil;
        let step = pc.step * self.dpr;
        if pc.is_clean() {
            // 干净的实线：直线段只要两个端点，圆弧才按 step 压平。按 step 取样的点只给抖动、粗细起伏和虚线切段用；
            // 横跨一屏的直角线每 2 像素一个点，一屏几百条线就是几十万段，编码和 GPU 都按段数算（缩到全景那一段的尖峰）。
            if dash[0] + dash[1] <= 0.0 {
                let points = c.flatten(step);
                if points.len() > 1 {
                    out.push(Prim::Line { points, color: self.color, width: self.width });
                }
                return;
            }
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
        let dashed = dash[0] + dash[1] > 0.0;
        let seed = (self.seed as u32).wrapping_mul(31).wrapping_add(sub.wrapping_mul(977));
        for (i, run) in runs.into_iter().enumerate() {
            // 闭合形状是"一笔画完"：收笔越过起点一小段，所以拆成一条开放线（虚线本来就是开放的段）。
            let (run, base) = match run.closed && pc.overshoot > 0.0 {
                true => unclose(run, pc.overshoot * self.dpr, unit),
                false => (run, None),
            };
            self.stroke(out, &run, hash32(seed.wrapping_add(i as u32)), anchor, Ink { unit, base, dashed });
        }
    }

    /// 一条取样线画成每遍一个实心带状多边形。
    fn stroke(&self, out: &mut Vec<Prim>, run: &Run, seed: u32, anchor: Point, ink: Ink) {
        let pc = self.pencil;
        let d = self.dpr;
        // 这条线的起止位置（尺寸单位）：两端按 taper 收细，长度按屏幕像素算，缩放时笔尖不变。
        let (s0, s1) = (run.pts[0].s, run.pts[run.pts.len() - 1].s);
        // 虚线每一段单独收笔，至少收一半，像手一段一段点出来的。
        let taper = if ink.dashed { pc.taper.max(0.5) } else { pc.taper };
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
                        // 越过起点的那一段往外漂一点：参考图里接口处的"出头"。
                        let drift = ink.base.map_or(0.0, |b| (q.s - b).max(0.0) * ink.unit * 0.5);
                        let j = wave(2, q.s, pc.jitter_wavelength) * pc.jitter * d + drift;
                        let head = ((q.s - s0) * ink.unit / (TAPER_HEAD * d)).min(1.0);
                        let tail = ((s1 - q.s) * ink.unit / (TAPER_TAIL * d)).min(1.0);
                        let t = 1.0 - taper * (1.0 - (head * 0.6 + 0.4).min(tail));
                        let hw = self.width / 2.0 * t * (1.0 + pc.width_var * wave(3, q.s, pc.width_wavelength));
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

/// 起笔、收笔收细的长度（屏幕像素，乘 dpr）：收笔比起笔长一点，和 lab/archive/old-canvas/sketch/ink.js 一致。
const TAPER_HEAD: f32 = 7.0;
const TAPER_TAIL: f32 = 12.0;

/// 一条线画成带子时要的几何背景：尺寸单位的像素数、闭合形状一圈的长度（有值说明这条线越过了起点）、是不是虚线的一段。
struct Ink {
    unit: f32,
    base: Option<f32>,
    dashed: bool,
}

/// 闭合取样线 → 一笔：回到起点后继续沿线走 tail 像素（收笔越过起点）。返回这条线和一圈的长度（尺寸单位）。
fn unclose(mut run: Run, tail: f32, unit: f32) -> (Run, Option<f32>) {
    let len = run.len;
    let first = run.pts[0];
    let extra: Vec<_> = run.pts[1..].iter().take_while(|q| q.s * unit <= tail).map(|q| path::Sample { s: q.s + len, ..*q }).collect();
    run.pts.push(path::Sample { s: len, ..first });
    run.pts.extend(extra);
    run.closed = false;
    (run, Some(len))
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

/// 样条取样的点数：一条完整的 S 形，够平滑、够便宜。
const SAMPLE_POINTS: usize = 32;
/// 样条的线最粗占盒子高度的几分之几：荧光笔、水彩这种宽笔缩到这个粗细，免得糊满格子。
const SAMPLE_MAX_FILL: f32 = 0.5;

/// 工具条里一种画笔的样子：用它自己的配方在 r 里画一条固定的、平缓的 S 形线（压力满），走的是和手画同一个 `brush`。
/// 线宽按 1 世界单位 = 1 逻辑像素（dpr 倍），宽笔按 `SAMPLE_MAX_FILL` 缩细；S 形的振幅是盒子高度减去线宽，所以整条线都在盒子里。
pub fn sample(out: &mut Vec<Prim>, r: Rect, b: &kb_theme::Brush, color: Color, dpr: f32, seed: u64) {
    let (cy, h, w) = ((r[1] + r[3]) / 2.0, r[3] - r[1], r[2] - r[0]);
    let pad = w * 0.5 * 0.5 * 0.5;
    let (x0, span) = (r[0] + pad, (w - 2.0 * pad).max(1.0));
    let scale = dpr.min(h * SAMPLE_MAX_FILL / b.width.max(1e-6));
    let amp = (h - b.width * scale) * 0.5 * 0.5;
    let line: Vec<[f64; 3]> = (0..=SAMPLE_POINTS)
        .map(|k| k as f32 / SAMPLE_POINTS as f32)
        .map(|t| [(x0 + span * t) as f64, (cy - amp * (t * std::f32::consts::TAU).sin()) as f64, 1.0])
        .collect();
    brush(out, &line, b, color, scale, dpr, seed);
}

/// 界面线的圆角矩形边框（选中框、手柄、框选框，marks.rs）：屏上的干净实线，不按铅笔抖；corner 是角形（同 Prim::Fill），
/// 选中框跟着卡的连续曲率角。和 `Pen::border` 同在这一个文件（check-deps 规则八：边框只有这里出）。
pub fn ring(out: &mut Vec<Prim>, r: Rect, radius: f32, corner: f32, color: Color, width: f32) {
    if width > 0.05 && color[3] > 0.0 {
        out.push(Prim::Stroke { rect: r, radius, corner, color, width, dash: [0.0, 0.0] });
    }
}
