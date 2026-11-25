//! 平铺图案：排线、网点、铅笔颗粒、桌面底纹（方格、点阵、横线）、纸卡的扫描纸纹。算法和实验室一样（lab/fills.js、lab/pencil.js、lab/paper.js），
//! 用同一个 hash32，所以图案逐像素对得上。每种图案只有一个颜色，先算一张"浓度"表，再乘颜色出图。
//! 生成好的图按（种类、RGB）缓存，一帧没用到的丢掉（纸纹除外：它是 1 MB 的图，每张卡都用，丢了回来要重做）。透明度不进缓存键：淡出、级别过渡时透明度每帧都在变，
//! 带进键就会每档重新生成、重新上传；图按不透明做，透明度在 encode.rs 画的时候用 with_alpha 乘上。

use std::{borrow::Cow, collections::HashMap};

use kb_scene::draw::{Color, Tile};
use vello::peniko::{Blob, Extend, ImageAlphaType, ImageBrush, ImageData, ImageFormat};

#[derive(PartialEq, Eq, Hash)]
struct Key {
    tile: [u32; 2],
    rgb: [u8; 3],
}

#[derive(Default)]
pub struct Tiles {
    cache: HashMap<Key, (ImageBrush, bool)>,
}

impl Tiles {
    pub fn get(&mut self, tile: Tile, color: Color) -> &ImageBrush {
        let rgb = [0, 1, 2].map(|i| (color[i].clamp(0.0, 1.0) * 255.0).round() as u8);
        let entry = self.cache.entry(Key { tile: code(tile), rgb }).or_insert_with(|| (image(tile, rgb), true));
        entry.1 = true;
        &entry.0
    }

    /// 一帧结束：丢掉这帧没用到的图；纸纹常驻。
    pub fn sweep(&mut self) {
        self.cache.retain(|k, (_, used)| std::mem::take(used) || k.tile == code(Tile::Paper));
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
        Tile::Paper => [9, 0],
    }
}

/// 浓度表：每个像素 0–1，叠加按"同色叠色"（a + b·(1−a)）。
#[derive(Clone)]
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
}

/// 纸卡的纸纹：ambientCG 的 Paper001（CC0，ambientcg.com/a/Paper001）彩色图转灰度、缩到 512、拉满对比度，
/// 本身无缝平铺。浓度 = 1 − 亮度：纸面暗处（纤维、凹处）浓，主题的颜色透明度决定最暗处压暗多少。
const PAPER: &[u8] = include_bytes!("../../../assets/texture/paper-fiber.png");

/// 只解一次：纸纹在每张卡上用，换颜色也是同一张浓度表。
static PAPER_MASK: std::sync::LazyLock<Mask> = std::sync::LazyLock::new(|| {
    let mut reader = png::Decoder::new(std::io::Cursor::new(PAPER)).read_info().expect("纸纹图是编进程序的 PNG");
    let mut buf = vec![0; reader.output_buffer_size().expect("纸纹图尺寸")];
    let info = reader.next_frame(&mut buf).expect("纸纹图解码");
    let n = info.width as usize;
    Mask { n, a: buf[..n * n].iter().map(|v| 1.0 - *v as f32 / 255.0).collect() }
});

/// 32 位整数哈希，位运算和 lab/pencil.js 的 hash 一样（和 kb-scene 笔触用的那份同源：渲染器不认识 kb-scene 里除 draw 以外的东西，所以这里只留颗粒用的一份）。
fn hash32(mut x: u32) -> u32 {
    x ^= x >> 16;
    x = x.wrapping_mul(0x7feb_352d);
    x ^= x >> 15;
    x = x.wrapping_mul(0x846c_a68b);
    x ^ (x >> 16)
}

fn mask(t: Tile) -> Cow<'static, Mask> {
    Cow::Owned(match t {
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
        Tile::Paper => return Cow::Borrowed(&*PAPER_MASK),
    })
}

fn image(t: Tile, rgb: [u8; 3]) -> ImageBrush {
    let m = mask(t);
    let data: Vec<u8> = m.a.iter().flat_map(|a| [rgb[0], rgb[1], rgb[2], (a * 255.0).round().clamp(0.0, 255.0) as u8]).collect();
    let image = ImageData { data: Blob::from(data), format: ImageFormat::Rgba8, alpha_type: ImageAlphaType::Alpha, width: m.n as u32, height: m.n as u32 };
    ImageBrush::new(image).with_extend(Extend::Repeat)
}
