//! 平铺图案：排线、网点、铅笔颗粒、纸面底纹。算法和实验室一样（lab/fills.js、lab/pencil.js、lab/paper.js），
//! 用同一个 hash32，所以图案逐像素对得上。每种图案只有一个颜色，先算一张"浓度"表，再乘颜色出图。
//! 生成好的图按（种类、颜色）缓存，一帧没用到的丢掉。

use std::collections::HashMap;

use kb_scene::{
    draw::{Color, Tile},
    noise::hash32,
};
use vello::peniko::{Blob, Extend, ImageAlphaType, ImageBrush, ImageData, ImageFormat};

#[derive(PartialEq, Eq, Hash)]
struct Key {
    tile: [u32; 2],
    color: [u8; 4],
}

#[derive(Default)]
pub struct Tiles {
    cache: HashMap<Key, (ImageBrush, bool)>,
}

impl Tiles {
    pub fn get(&mut self, tile: Tile, color: Color) -> &ImageBrush {
        let key = Key { tile: code(tile), color: color.map(|v| (v.clamp(0.0, 1.0) * 255.0).round() as u8) };
        let entry = self.cache.entry(key).or_insert_with(|| (image(tile, color), true));
        entry.1 = true;
        &entry.0
    }

    pub fn sweep(&mut self) {
        self.cache.retain(|_, (_, used)| std::mem::take(used));
    }
}

fn code(t: Tile) -> [u32; 2] {
    match t {
        Tile::Hatch => [0, 0],
        Tile::Dots => [1, 0],
        Tile::Grain(a) => [2, (a * 100.0).round() as u32],
        Tile::Grid(s) => [3, s.round() as u32],
        Tile::DotGrid(s) => [4, s.round() as u32],
        Tile::Lines(s) => [5, s.round() as u32],
        Tile::Fiber => [6, 0],
        Tile::Chalk => [7, 0],
        Tile::Noise => [8, 0],
    }
}

/// 浓度表：每个像素 0–1，叠加按"同色叠色"（a + b·(1−a)）。
struct Mask {
    n: usize,
    a: Vec<f32>,
}

impl Mask {
    fn new(n: usize) -> Self {
        Self { n, a: vec![0.0; n * n] }
    }
    fn over(&mut self, x: i32, y: i32, v: f32) {
        let n = self.n as i32;
        let i = (y.rem_euclid(n) * n + x.rem_euclid(n)) as usize;
        self.a[i] += v.clamp(0.0, 1.0) * (1.0 - self.a[i]);
    }
    fn fill(&mut self, v: f32) {
        self.a.iter_mut().for_each(|a| *a = v);
    }
    /// 圆点（中心、半径），边缘按距离抗锯齿。
    fn disc(&mut self, cx: f32, cy: f32, r: f32, v: f32) {
        for y in (cy - r - 1.0).floor() as i32..=(cy + r + 1.0).ceil() as i32 {
            for x in (cx - r - 1.0).floor() as i32..=(cx + r + 1.0).ceil() as i32 {
                let d = (x as f32 + 0.5 - cx).hypot(y as f32 + 0.5 - cy);
                let cov = (r + 0.5 - d).clamp(0.0, 1.0);
                if cov > 0.0 {
                    self.over(x, y, v * cov);
                }
            }
        }
    }
    /// 一笔细线（一串点），同一笔里每个像素只取最大覆盖，不自己叠自己。
    fn stroke(&mut self, pts: impl Iterator<Item = [f32; 2]>, v: f32) {
        let mut cov: HashMap<(i32, i32), f32> = HashMap::new();
        for [px, py] in pts {
            for y in (py - 1.0).floor() as i32..=(py + 1.0).ceil() as i32 {
                for x in (px - 1.0).floor() as i32..=(px + 1.0).ceil() as i32 {
                    let d = (x as f32 + 0.5 - px).hypot(y as f32 + 0.5 - py);
                    let c = (1.0 - d).clamp(0.0, 1.0);
                    let e = cov.entry((x, y)).or_default();
                    *e = e.max(c);
                }
            }
        }
        for ((x, y), c) in cov {
            self.over(x, y, v * c);
        }
    }
}

/// 0..1 的随机数，同 lab/paper.js 的 rnd。
fn rnd(i: u32) -> f32 {
    (hash32(i.wrapping_mul(2_654_435_761)) as f64 / 4_294_967_296.0) as f32
}

fn mask(t: Tile) -> Mask {
    match t {
        Tile::Hatch => {
            let n = 8;
            let mut m = Mask::new(n);
            m.fill(0.3);
            for y in 0..n as i32 {
                for x in 0..n as i32 {
                    // 斜线 x + y = n（平铺后每格一条），线宽约 1.1 像素。
                    let s = (x as f32 + 0.5 + y as f32 + 0.5).rem_euclid(n as f32);
                    let d = s.min(n as f32 - s) / std::f32::consts::SQRT_2;
                    m.over(x, y, (1.05 - d).clamp(0.0, 1.0));
                }
            }
            m
        }
        Tile::Dots => {
            let n = 6;
            let mut m = Mask::new(n);
            m.fill(0.35);
            m.disc(0.0, 0.0, 1.5, 1.0);
            m.disc(3.0, 3.0, 1.5, 1.0);
            m
        }
        Tile::Grain(amount) => {
            let n = 128usize;
            let mut m = Mask::new(n);
            let cell = |x: u32, y: u32| hash32((x & 127).wrapping_mul(7919).wrapping_add((y & 127).wrapping_mul(104_729))) as f32 / 4_294_967_296.0;
            for y in 0..n as u32 {
                for x in 0..n as u32 {
                    let fine = cell(x, y);
                    let blob = (cell(x >> 1, (y >> 1) + 999) + cell((x + 1) >> 1, ((y + 1) >> 1) + 999)) / 2.0;
                    m.a[y as usize * n + x as usize] = (1.0 - amount * ((0.55 * fine + 0.45 * blob) * 1.35).min(1.0)).max(0.0);
                }
            }
            m
        }
        Tile::Grid(s) | Tile::Lines(s) | Tile::DotGrid(s) => {
            let n = s.round().max(4.0) as usize;
            let mut m = Mask::new(n);
            for i in 0..n as i32 {
                match t {
                    Tile::Grid(_) => {
                        m.over(i, 0, 1.0);
                        m.over(0, i, 1.0);
                    }
                    Tile::Lines(_) => m.over(i, n as i32 - 1, 1.0),
                    _ => {}
                }
            }
            if matches!(t, Tile::DotGrid(_)) {
                m.disc(n as f32 / 2.0, n as f32 / 2.0, 1.2, 1.0);
            }
            m
        }
        Tile::Fiber => {
            // 纸纤维：许多短而弯的细线，方向随机。
            let n = 256;
            let mut m = Mask::new(n);
            for i in 0..260u32 {
                let (x, y) = (rnd(i) * n as f32, rnd(i + 10_000) * n as f32);
                let (a, l) = (rnd(i + 20_000) * std::f32::consts::PI, 4.0 + rnd(i + 30_000) * 14.0);
                let alpha = 0.25 + rnd(i + 40_000) * 0.6;
                let (c, e) = ([x + a.cos() * l * 0.5 + 2.0, y + a.sin() * l * 0.5], [x + a.cos() * l, y + a.sin() * l]);
                let steps = (l * 3.0) as usize;
                let pts = (0..=steps).map(|k| {
                    let t = k as f32 / steps as f32;
                    let u = 1.0 - t;
                    [u * u * x + 2.0 * u * t * c[0] + t * t * e[0], u * u * y + 2.0 * u * t * c[1] + t * t * e[1]]
                });
                m.stroke(pts, alpha);
            }
            m
        }
        Tile::Chalk => {
            // 粉笔灰：大片淡淡的擦痕 + 零星粉末。
            let n = 256;
            let mut m = Mask::new(n);
            for i in 0..40u32 {
                let (cx, cy, r) = (rnd(i) * n as f32, rnd(i + 10_000) * n as f32, 20.0 + rnd(i + 20_000) * 50.0);
                for y in (cy - r) as i32..=(cy + r) as i32 {
                    for x in (cx - r) as i32..=(cx + r) as i32 {
                        let d = (x as f32 + 0.5 - cx).hypot(y as f32 + 0.5 - cy) / r;
                        if d < 1.0 {
                            m.over(x, y, 0.35 * (1.0 - d));
                        }
                    }
                }
            }
            for i in 0..900u32 {
                m.over((rnd(i + 50_000) * n as f32) as i32, (rnd(i + 60_000) * n as f32) as i32, 1.0);
            }
            m
        }
        Tile::Noise => {
            let n = 256;
            let mut m = Mask::new(n);
            for i in 0..2600u32 {
                m.over((rnd(i) * n as f32) as i32, (rnd(i + 10_000) * n as f32) as i32, rnd(i + 70_000));
            }
            m
        }
    }
}

fn image(t: Tile, color: Color) -> ImageBrush {
    let m = mask(t);
    let rgb = [0, 1, 2].map(|i| (color[i].clamp(0.0, 1.0) * 255.0).round() as u8);
    let data: Vec<u8> = m.a.iter().flat_map(|a| [rgb[0], rgb[1], rgb[2], (a * color[3] * 255.0).round().clamp(0.0, 255.0) as u8]).collect();
    let image = ImageData { data: Blob::from(data), format: ImageFormat::Rgba8, alpha_type: ImageAlphaType::Alpha, width: m.n as u32, height: m.n as u32 };
    ImageBrush::new(image).with_extend(Extend::Repeat)
}
