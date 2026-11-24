//! 把标准形状的轮廓沿线取样：每个点带位置、朝外的法线、走过的长度。
//! 几何严格准确，铅笔笔触在这些点上叠加细小的变化。

use std::f32::consts::FRAC_PI_2;

use crate::draw::{Point, Rect};

#[derive(Clone, Copy, Debug)]
pub struct Sample {
    pub p: Point,
    pub n: Point,
    /// 沿线走过的长度，单位是形状自己的尺寸单位（屏幕像素 ÷ unit），缩放时纹路跟着形状走。
    pub s: f32,
}

/// 直线段，step 是屏幕像素，unit 是一个尺寸单位对应多少屏幕像素。
pub fn line(a: Point, b: Point, step: f32, unit: f32) -> Vec<Sample> {
    let d = [b[0] - a[0], b[1] - a[1]];
    let len = d[0].hypot(d[1]);
    if len == 0.0 {
        return Vec::new();
    }
    let n = [-d[1] / len, d[0] / len];
    let count = (len / step).ceil().max(1.0) as usize;
    (0..=count)
        .map(|i| {
            let k = i as f32 / count as f32;
            Sample { p: [a[0] + d[0] * k, a[1] + d[1] * k], n, s: len * k / unit }
        })
        .collect()
}

/// 圆角矩形的闭合轮廓（顺时针，从上边左端开始），不重复首点。另返回一圈的总长。
pub fn round_rect(r: Rect, radius: f32, step: f32, unit: f32) -> (Vec<Sample>, f32) {
    let [x0, y0, x1, y1] = r;
    let rad = radius.min((x1 - x0) / 2.0).min((y1 - y0) / 2.0).max(0.0);
    // 四条边 + 四个角，依次是：起点、方向（边）或圆心、起始角（角）。
    let corners = [[x1 - rad, y0 + rad], [x1 - rad, y1 - rad], [x0 + rad, y1 - rad], [x0 + rad, y0 + rad]];
    let sides = [
        ([x0 + rad, y0], [x1 - rad, y0], [0.0, -1.0]),
        ([x1, y0 + rad], [x1, y1 - rad], [1.0, 0.0]),
        ([x1 - rad, y1], [x0 + rad, y1], [0.0, 1.0]),
        ([x0, y1 - rad], [x0, y0 + rad], [-1.0, 0.0]),
    ];
    let mut out = Vec::new();
    let mut s = 0.0;
    for i in 0..4 {
        let (a, b, n) = sides[i];
        let len = (b[0] - a[0]).abs() + (b[1] - a[1]).abs();
        let count = (len / step).ceil() as usize;
        for j in 0..count {
            let k = j as f32 / count as f32;
            out.push(Sample { p: [a[0] + (b[0] - a[0]) * k, a[1] + (b[1] - a[1]) * k], n, s: s + len * k / unit });
        }
        s += len / unit;
        let arc = rad * FRAC_PI_2;
        let count = (arc / step).ceil() as usize;
        let start = -FRAC_PI_2 + i as f32 * FRAC_PI_2;
        for j in 0..count {
            let k = j as f32 / count as f32;
            let a = start + FRAC_PI_2 * k;
            let n = [a.cos(), a.sin()];
            let c = corners[i];
            out.push(Sample { p: [c[0] + rad * n[0], c[1] + rad * n[1]], n, s: s + arc * k / unit });
        }
        s += arc / unit;
    }
    (out, s)
}

/// 方角矩形的四条边，各自独立、两端各伸出 over 像素（便签的"出头"）。
pub fn sides(r: Rect, over: f32, step: f32, unit: f32) -> [Vec<Sample>; 4] {
    let [x0, y0, x1, y1] = r;
    [
        line([x0 - over, y0], [x1 + over, y0], step, unit),
        line([x1, y0 - over], [x1, y1 + over], step, unit),
        line([x1 + over, y1], [x0 - over, y1], step, unit),
        line([x0, y1 + over], [x0, y0 - over], step, unit),
    ]
}
