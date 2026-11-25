//! 画笔：皮肤、装饰、内容槽通过它画东西，它把结果记成图元。和实验室 lab/painter.js 一一对应：
//! 填充（含铺法、套色错位）、铅笔描边、文字（返回占用的高度，排版靠它）。
//! 坐标都是屏幕物理像素；k 是一个尺寸单位的像素数。dry = 只量高度不出图元（居中排版先量一遍）。

use std::sync::Arc;

use kb_theme::{Doodles, FillMode, Pencil, Rgba, TextStyle};

use crate::{
    doodle,
    draw::{Align, Color, Paint, Point, Prim, Rect, Text, Tile},
    measure,
    path::Contour,
    pencil::Pen,
};

pub struct Painter<'a> {
    pub out: &'a mut Vec<Prim>,
    pub k: f32,
    pub dpr: f32,
    pub pencil: &'a Pencil,
    pub seed: u64,
    /// 整体透明度（过渡、淡出）。
    pub opacity: f32,
    /// 节点中心：平铺纹理钉在这里，拖动时纹理跟着走。
    pub anchor: Point,
    /// 样式里没写字体时用的默认字体、等宽字体（全局）。
    pub font: &'a str,
    pub font_mono: &'a str,
    /// 线描图标（主题 [doodle.*]）。
    pub doodles: &'a Doodles,
    pub dry: bool,
}

/// 文字颜色 × 文字透明度。
pub fn text_color(ts: &TextStyle) -> Rgba {
    let [r, g, b, a] = ts.color.0;
    Rgba([r, g, b, a * ts.opacity])
}

impl Painter<'_> {
    fn fade(&self, c: Rgba) -> Color {
        let [r, g, b, a] = c.0;
        [r, g, b, a * self.opacity]
    }

    /// 填充。offset：套色错位（屏幕像素，乘 dpr 前的值），只给主体底色用。
    pub fn fill(&mut self, c: &Contour, color: Rgba, mode: FillMode, offset: [f32; 2]) {
        let color = self.fade(color);
        if self.dry || color[3] <= 0.0 || mode == FillMode::None {
            return;
        }
        let [dx, dy] = offset.map(|v| v * self.dpr);
        let ring: Vec<Point> = c.flatten(self.dpr).into_iter().map(|p| [p[0] + dx, p[1] + dy]).collect();
        let [x0, y0, x1, y1] = c.bounds();
        let tile = |tile| Paint::Tile { tile, color, anchor: self.anchor, scale: self.dpr };
        // 铺法的比例和实验室 lab/fills.js 一样。
        let paint = match mode {
            FillMode::Solid | FillMode::None => Paint::Solid(color),
            FillMode::Wash => {
                let at = |k: f32| [color[0], color[1], color[2], color[3] * k];
                let center = [(x0 + x1) / 2.0 + dx, (y0 + y1) / 2.0 - (y1 - y0) * 0.1 + dy];
                Paint::Radial { center, radius: (x1 - x0).hypot(y1 - y0) / 2.0, stops: [(0.0, at(0.45)), (0.75, at(0.8)), (1.0, at(1.0))] }
            }
            FillMode::Hatch => tile(Tile::Hatch),
            FillMode::Dots => tile(Tile::Dots),
            FillMode::Grain => tile(Tile::Grain(0.6)),
        };
        self.out.push(match paint {
            Paint::Solid(color) => Prim::Poly { rings: vec![ring], color },
            paint => Prim::Area { rings: vec![ring], paint },
        });
    }

    /// 纸纹：在 c 里铺一层扫描纸纹（color × 纹理浓度，极淡），钉在节点中心、按尺寸单位缩放（放大到 max_scale 为止，近看不糊成灰斑）：拖动、缩放都跟着纸走。透明就不铺。
    pub fn grain(&mut self, c: &Contour, color: Rgba, max_scale: f32) {
        let color = self.fade(color);
        if self.dry || color[3] <= 0.0 {
            return;
        }
        let ring = c.flatten(self.dpr);
        self.out.push(Prim::Area { rings: vec![ring], paint: Paint::Tile { tile: Tile::Paper, color, anchor: self.anchor, scale: self.k.min(max_scale) } });
    }

    /// 位图铺满 rect（多出的裁掉），跟着整体透明度。src 是知识库里的相对路径（Arc：内容缓存里那份，逐帧只加引用计数）。
    pub fn image(&mut self, rect: Rect, src: &Arc<str>) {
        if self.dry || self.opacity <= 0.0 {
            return;
        }
        self.out.push(Prim::Image { rect, src: src.clone(), alpha: self.opacity });
    }

    /// 几何线（[pencil] 那组，干净）。width 是屏幕像素，dash 是尺寸单位。
    pub fn line(&mut self, c: &Contour, color: Rgba, width: f32, dash: [f32; 2], sub: u32) {
        if self.dry {
            return;
        }
        let pen = Pen { pencil: self.pencil, color: self.fade(color), width, dpr: self.dpr, seed: self.seed };
        pen.line(self.out, c, self.k, dash, sub, self.anchor);
    }

    /// 画的线（有笔压）：清单的方框和勾、标题下那一笔。几何线（纸边、细线）走 line。
    pub fn brush(&mut self, c: &Contour, color: Rgba, width: f32, sub: u32) {
        if self.dry {
            return;
        }
        let pencil = self.pencil.drawn();
        let pen = Pen { pencil: &pencil, color: self.fade(color), width, dpr: self.dpr, seed: self.seed };
        pen.line(self.out, c, self.k, [0.0, 0.0], sub, self.anchor);
    }

    /// 一枚线描图标（画的线），左上角 at、边长 size（屏幕像素）；tint 是淡彩层的颜色（没有就不画）。名字不在主题里就不画。
    #[allow(clippy::too_many_arguments)]
    pub fn doodle(&mut self, name: &str, at: Point, size: f32, ink: Rgba, paper: Rgba, tint: Option<Rgba>, width: f32) {
        let Some(d) = self.doodles.get(name) else { return };
        if self.dry || size < 1.0 {
            return;
        }
        let ink = doodle::Ink { ink: self.fade(ink), paper: self.fade(paper), tint: tint.map(|t| self.fade(t)), width };
        let seed = name.bytes().fold(self.seed, |h, b| crate::noise::hash(h ^ b as u64));
        doodle::paint(self.out, d, at, size, &ink, &self.pencil.drawn(), self.dpr, self.k, seed);
    }

    /// 文字：x, y 是左上角（居中时 x 是中线），max_w 是像素。返回占用的高度（像素）。
    #[allow(clippy::too_many_arguments)]
    pub fn text(&mut self, s: &str, ts: &TextStyle, x: f32, y: f32, max_w: f32, align: Align, max_lines: f32) -> f32 {
        let n = max_lines.round();
        if s.is_empty() || n <= 0.0 || max_w <= 0.0 {
            return 0.0;
        }
        let width = max_w / self.k;
        let lines = measure::wrap(s, ts.size, width, n as usize);
        let lh = ts.size * ts.line_height * self.k;
        let color = self.fade(text_color(ts));
        if !self.dry && color[3] > 0.0 {
            let font = if ts.font.0.is_empty() { self.font } else { ts.font.0 };
            let left = if align == Align::Center { x - max_w / 2.0 } else { x };
            self.out.push(Prim::Text(Text {
                text: lines.join("\n"),
                font: font.to_string(),
                origin: [left, y],
                size: ts.size,
                weight: ts.weight,
                line_height: ts.line_height,
                max_width: width,
                max_lines: lines.len() as u32,
                align,
                color,
                scale: self.k,
            }));
        }
        lines.len() as f32 * lh
    }
}
