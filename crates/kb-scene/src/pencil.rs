//! 铅笔笔触：把一条取好样的标准轮廓画成 1–3 遍细线。每遍有固定的小错位和更淡的颜色，
//! 沿法线有细小抖动，线宽平滑变化。都是屏幕像素，种子取元素 id，所以缩放、拖动时不闪。
//! 圆角矩形的边框（卡片和界面控件共用）只有 `Pen::border` 一个入口：笔触参数全关时就是标准描边。

use kb_theme::Pencil;

use crate::{
    draw::{Color, Point, Prim, Rect},
    noise,
    outline::{self, Sample},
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
    /// 圆角矩形的边框。干净线条直接描边；否则铅笔笔触，sharp（尖角形状）且有出头时四条边各自出头。
    /// unit：形状的尺寸单位换成屏幕像素的倍数（纹路跟着形状缩放）。
    pub fn border(&self, out: &mut Vec<Prim>, r: Rect, radius: f32, unit: f32, sharp: bool) {
        if self.width <= 0.0 || self.color[3] <= 0.0 {
            return;
        }
        let pc = self.pencil;
        if pc.is_clean() {
            out.push(Prim::Stroke { rect: r, radius, color: self.color, width: self.width });
            return;
        }
        let step = pc.step * self.dpr;
        if sharp && pc.overshoot > 0.0 {
            for (i, side) in outline::sides(r, pc.overshoot * self.dpr, step, unit).iter().enumerate() {
                Pen { seed: self.seed ^ (i as u64 + 1), ..*self }.stroke(out, side, None);
            }
        } else {
            let (line, len) = outline::round_rect(r, radius, step, unit);
            self.stroke(out, &line, Some(len));
        }
    }

    /// 一条线画成几个实心带状多边形。闭合轮廓传一圈的总长 loop_len，不闭合传 None。
    pub fn stroke(&self, out: &mut Vec<Prim>, line: &[Sample], loop_len: Option<f32>) {
        let pc = self.pencil;
        for pass in 0..pc.passes.round().max(1.0) as u64 {
            let seed = noise::hash(self.seed ^ noise::hash(pass));
            // 第一遍在原位，后面几遍各自错开一点。
            let shift = if pass == 0 { [0.0, 0.0] } else { [noise::signed(seed), noise::signed(seed + 1)].map(|v| v * pc.offset * self.dpr) };
            let wave = |seed: u64, s: f32, wl: f32| {
                let x = s / wl.max(f32::EPSILON);
                match loop_len {
                    Some(total) => noise::looped(seed, x, total / wl.max(f32::EPSILON)),
                    None => noise::smooth(seed, x),
                }
            };
            let edge = |side: f32| -> Vec<Point> {
                line.iter()
                    .map(|q| {
                        let j = wave(seed + 2, q.s, pc.jitter_wavelength) * pc.jitter * self.dpr;
                        let hw = self.width / 2.0 * (1.0 + pc.width_var * wave(seed + 3, q.s, pc.width_wavelength));
                        let d = j + side * hw;
                        [q.p[0] + shift[0] + q.n[0] * d, q.p[1] + shift[1] + q.n[1] * d]
                    })
                    .collect()
            };
            let (outer, mut inner) = (edge(1.0), edge(-1.0));
            inner.reverse();
            let rings = if loop_len.is_some() { vec![outer, inner] } else { vec![outer.into_iter().chain(inner).collect()] };
            let mut color = self.color;
            color[3] *= pc.fade.powi(pass as i32);
            out.push(Prim::Poly { rings, color });
        }
    }
}
