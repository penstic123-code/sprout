//! 铅笔笔触：把一条标准轮廓画成 1–3 遍细线。每遍有固定的小错位和更淡的颜色，
//! 沿法线有细小抖动，线宽平滑变化，尖角处出头，颗粒乘在透明度上。和实验室 lab/pencil.js 同一个算法、同一个哈希。
//! 偏移、抖动、出头都是屏幕像素；种子取元素 id，所以缩放、拖动时不闪。
//! 圆角矩形的边框（卡片和界面控件共用）入口是 `Pen::border`，任意轮廓是 `Pen::line`：笔触参数全关时就是标准描边。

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
