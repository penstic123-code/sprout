//! 标准几何：轮廓 = 一串首尾相接的直线段和圆弧。填充和铅笔描边都从同一份轮廓来，
//! 所以底色和线条严丝合缝。和实验室 lab/geom.js 同一个算法（两边逐行对应，改一边要改另一边）。
//! 取样点带位置、朝外的法线、沿线走过的长度 s（单位是形状自己的尺寸单位，缩放时纹路跟着形状走）。

use std::f32::consts::{FRAC_PI_2, PI, TAU};

use crate::draw::Point;

#[derive(Clone, Copy, Debug)]
enum Seg {
    Line { a: Point, b: Point },
    /// 角度按屏幕坐标（y 向下），a1 > a0 是顺时针。
    Arc { c: Point, r: f32, a0: f32, a1: f32 },
}

#[derive(Clone, Debug, Default)]
pub struct Contour {
    segs: Vec<Seg>,
    start: Point,
    at: Point,
    pub closed: bool,
}

impl Contour {
    pub fn new(x: f32, y: f32) -> Self {
        Self { segs: Vec::new(), start: [x, y], at: [x, y], closed: false }
    }

    pub fn line(&mut self, x: f32, y: f32) -> &mut Self {
        if (x - self.at[0]).hypot(y - self.at[1]) > 1e-4 {
            self.segs.push(Seg::Line { a: self.at, b: [x, y] });
        }
        self.at = [x, y];
        self
    }

    pub fn arc(&mut self, cx: f32, cy: f32, r: f32, a0: f32, a1: f32) -> &mut Self {
        if r <= 0.0 {
            return self;
        }
        self.line(cx + r * a0.cos(), cy + r * a0.sin());
        self.segs.push(Seg::Arc { c: [cx, cy], r, a0, a1 });
        self.at = [cx + r * a1.cos(), cy + r * a1.sin()];
        self
    }

    pub fn close(&mut self) -> &mut Self {
        let [x, y] = self.start;
        self.line(x, y);
        self.closed = true;
        self
    }

    pub fn done(&mut self) -> Self {
        std::mem::take(self)
    }

    /// 外接矩形 [x0, y0, x1, y1]。
    pub fn bounds(&self) -> [f32; 4] {
        let mut b = [self.start[0], self.start[1], self.start[0], self.start[1]];
        let mut add = |p: Point| b = [b[0].min(p[0]), b[1].min(p[1]), b[2].max(p[0]), b[3].max(p[1])];
        for s in &self.segs {
            match *s {
                Seg::Line { b, .. } => add(b),
                Seg::Arc { c, r, .. } => {
                    add([c[0] - r, c[1] - r]);
                    add([c[0] + r, c[1] + r]);
                }
            }
        }
        b
    }

    /// 压平成折线（填充用）。step 是屏幕像素。
    pub fn flatten(&self, step: f32) -> Vec<Point> {
        let mut out = vec![self.start];
        for s in &self.segs {
            match *s {
                Seg::Line { b, .. } => out.push(b),
                Seg::Arc { c, r, a0, a1 } => {
                    let n = ((r * (a1 - a0).abs()) / step.max(0.5)).ceil().max(1.0) as usize;
                    out.extend((1..=n).map(|i| {
                        let a = a0 + (a1 - a0) * i as f32 / n as f32;
                        [c[0] + r * a.cos(), c[1] + r * a.sin()]
                    }));
                }
            }
        }
        out
    }
}

/// 装饰插几何的钩子：沿上边（从左往右）、下边（从右往左）走到时调用。
pub type Hook<'a> = &'a mut dyn FnMut(&mut Contour);

/// 圆角矩形，顺时针，从上边左端开始。圆角超过短边一半时取一半——胶囊和圆都是它的特例。
pub fn round_rect(x0: f32, y0: f32, x1: f32, y1: f32, r: f32, top: Option<Hook>, bottom: Option<Hook>) -> Contour {
    let r = r.min((x1 - x0) / 2.0).min((y1 - y0) / 2.0).max(0.0);
    let mut c = Contour::new(x0 + r, y0);
    if let Some(h) = top {
        h(&mut c);
    }
    c.line(x1 - r, y0).arc(x1 - r, y0 + r, r, -FRAC_PI_2, 0.0);
    c.line(x1, y1 - r).arc(x1 - r, y1 - r, r, 0.0, FRAC_PI_2);
    if let Some(h) = bottom {
        h(&mut c);
    }
    c.line(x0 + r, y1).arc(x0 + r, y1 - r, r, FRAC_PI_2, PI);
    c.line(x0, y0 + r).arc(x0 + r, y0 + r, r, PI, TAU * 0.75);
    c.close().done()
}

/// 简单的圆角矩形（没有钩子）。
pub fn rect(r: [f32; 4], radius: f32) -> Contour {
    round_rect(r[0], r[1], r[2], r[3], radius, None, None)
}

pub fn polyline(pts: &[Point], closed: bool) -> Contour {
    let mut c = Contour::new(pts[0][0], pts[0][1]);
    for p in &pts[1..] {
        c.line(p[0], p[1]);
    }
    if closed {
        c.close();
    }
    c.done()
}

#[derive(Clone, Copy, Debug)]
pub struct Sample {
    pub p: Point,
    pub n: Point,
    /// 沿线走过的长度，尺寸单位。
    pub s: f32,
}

/// 一条取样线。闭合的不重复首点，len 是一圈总长（尺寸单位）。
#[derive(Clone, Debug, Default)]
pub struct Run {
    pub pts: Vec<Sample>,
    pub closed: bool,
    pub len: f32,
}

struct SegSamples {
    pts: Vec<(Point, Point, f32)>,
    len: f32,
    t0: Point,
    t1: Point,
}

fn seg_samples(seg: &Seg, step: f32) -> SegSamples {
    match *seg {
        Seg::Line { a, b } => {
            let d = [b[0] - a[0], b[1] - a[1]];
            let len = d[0].hypot(d[1]);
            let t = [d[0] / len, d[1] / len];
            let count = (len / step).ceil().max(1.0) as usize;
            let pts = (0..=count)
                .map(|i| {
                    let k = i as f32 / count as f32;
                    ([a[0] + d[0] * k, a[1] + d[1] * k], [t[1], -t[0]], len * k)
                })
                .collect();
            SegSamples { pts, len, t0: t, t1: t }
        }
        Seg::Arc { c, r, a0, a1 } => {
            let dir = (a1 - a0).signum();
            let len = r * (a1 - a0).abs();
            let count = (len / step).ceil().max(1.0) as usize;
            let pts = (0..=count)
                .map(|i| {
                    let a = a0 + (a1 - a0) * i as f32 / count as f32;
                    let (s, co) = a.sin_cos();
                    ([c[0] + r * co, c[1] + r * s], [co * dir, s * dir], len * i as f32 / count as f32)
                })
                .collect();
            let tan = |a: f32| [-a.sin() * dir, a.cos() * dir];
            SegSamples { pts, len, t0: tan(a0), t1: tan(a1) }
        }
    }
}

fn sharp(t1: Point, t0: Point) -> bool {
    t1[0] * t0[0] + t1[1] * t0[1] < 0.9
}

/// 轮廓 → 若干条取样线。step 是屏幕像素，unit 是一个尺寸单位的像素数。
/// over > 0 时在尖角处断开，每条线两端各沿切线伸出 over 像素（铅笔的"出头"）。
pub fn sample(c: &Contour, step: f32, unit: f32, over: f32) -> Vec<Run> {
    let mut segs: Vec<SegSamples> = c.segs.iter().map(|s| seg_samples(s, step)).collect();
    let n = segs.len();
    if n == 0 {
        return Vec::new();
    }
    let corner_at = |segs: &[SegSamples], i: usize| sharp(segs[(i + n - 1) % n].t1, segs[i].t0);
    let split = over > 0.0 && (0..n).any(|i| (i > 0 || c.closed) && corner_at(&segs, i));
    if split && c.closed {
        if let Some(j) = (0..n).find(|&i| corner_at(&segs, i)) {
            segs.rotate_left(j);
        }
    }
    struct Building {
        run: Run,
        t0: Point,
        t1: Point,
    }
    let mut runs: Vec<Building> = Vec::new();
    for i in 0..n {
        if runs.is_empty() || (split && sharp(segs[i - 1].t1, segs[i].t0)) {
            runs.push(Building { run: Run::default(), t0: segs[i].t0, t1: segs[i].t0 });
        }
        let b = runs.last_mut().expect("刚放进去");
        let base = b.run.len;
        let skip = usize::from(!b.run.pts.is_empty());
        for &(p, nn, d) in &segs[i].pts[skip..] {
            b.run.pts.push(Sample { p, n: nn, s: (base + d) / unit });
        }
        b.run.len += segs[i].len;
        b.t1 = segs[i].t1;
    }
    runs.into_iter()
        .map(|Building { mut run, t0, t1 }| {
            run.len /= unit;
            if !split && c.closed {
                run.closed = true;
                run.pts.pop();
            } else if over > 0.0 {
                let (a, b) = (run.pts[0], run.pts[run.pts.len() - 1]);
                run.pts.insert(0, Sample { p: [a.p[0] - t0[0] * over, a.p[1] - t0[1] * over], s: a.s - over / unit, ..a });
                run.pts.push(Sample { p: [b.p[0] + t1[0] * over, b.p[1] + t1[1] * over], s: b.s + over / unit, ..b });
            }
            run
        })
        .collect()
}

/// 虚线：按沿线长度（尺寸单位）把取样线切成几段开放的线。
pub fn dash(runs: Vec<Run>, pattern: [f32; 2]) -> Vec<Run> {
    let period = pattern[0] + pattern[1];
    if period <= 0.0 {
        return runs;
    }
    let mut out: Vec<Run> = Vec::new();
    for r in runs {
        let mut open = false;
        for p in r.pts {
            let on = p.s.rem_euclid(period) < pattern[0];
            if on {
                if !open {
                    out.push(Run::default());
                    open = true;
                }
                out.last_mut().expect("刚放进去").pts.push(p);
            } else {
                open = false;
            }
        }
    }
    out.retain(|r| r.pts.len() > 1);
    out
}
