//! 画笔：皮肤、装饰、内容槽通过它画东西，它把结果记成图元。和实验室 lab/archive/old-canvas/painter.js 一一对应：
//! 填充（含铺法）、铅笔描边、文字（返回占用的高度，排版靠它）。
//! 坐标都是屏幕物理像素；k 是一个尺寸单位的像素数。dry = 只量高度不出图元（居中排版先量一遍）。

use std::sync::Arc;

use kb_theme::{Doodles, FillMode, Pencil, Rgba, TextStyle, Theme};

use crate::{
    content::BodyLink,
    doodle,
    draw::{Align, Color, Paint, Point, Prim, Rect, Span, Text},
    measure,
    path::Contour,
    pencil::Pen,
};

pub struct Painter<'a> {
    /// 屏上圆角小于它（物理像素，[lod] corner × dpr）就按圆弧画（sheet::corner）。
    pub corner_min: f32,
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
    /// 就地编辑时文字交给 egui 画，这里跳过 `Prim::Text` 但照常画标题荧光笔 / 下划线等装饰，做到边打字就是成品样式。
    pub hide_text: bool,
    /// 标题显示的唯一规则（空标题 → 灰的"无标题"）要看主题。
    pub theme: &'a Theme,
}

/// 文字颜色 × 文字透明度。
pub fn text_color(ts: &TextStyle) -> Rgba {
    let [r, g, b, a] = ts.color.0;
    Rgba([r, g, b, a * ts.opacity])
}

impl<'a> Painter<'a> {
    /// 唯一的构造处（check-rules 守着）：字体、笔、小图标、圆弧阈值都从主题取，调用方只给"画在哪、多大、什么种子、多透"。
    pub fn new(out: &'a mut Vec<Prim>, theme: &'a Theme, k: f32, dpr: f32, seed: u64, opacity: f32, anchor: Point) -> Self {
        Painter {
            out,
            k,
            dpr,
            pencil: &theme.pencil,
            seed,
            opacity,
            anchor,
            font: &theme.global.font,
            font_mono: &theme.global.font_mono,
            doodles: &theme.doodle,
            corner_min: theme.lod.corner * dpr,
            dry: false,
            hide_text: false,
            theme,
        }
    }

    pub(crate) fn fade(&self, c: Rgba) -> Color {
        c.alpha(self.opacity)
    }

    /// 填充。
    pub fn fill(&mut self, c: &Contour, color: Rgba, mode: FillMode) {
        let color = self.fade(color);
        if self.dry || color[3] <= 0.0 || mode == FillMode::None {
            return;
        }
        let ring = c.flatten(self.dpr);
        let [x0, y0, x1, y1] = c.bounds();
        // 晕染的比例和实验室 lab/archive/old-canvas/fills.js 一样。
        let paint = match mode {
            FillMode::Solid | FillMode::None => Paint::Solid(color),
            FillMode::Wash => {
                let at = |k: f32| [color[0], color[1], color[2], color[3] * k];
                let center = [(x0 + x1) / 2.0, (y0 + y1) / 2.0 - (y1 - y0) * 0.1];
                Paint::Radial { center, radius: (x1 - x0).hypot(y1 - y0) / 2.0, stops: [(0.0, at(0.45)), (0.75, at(0.8)), (1.0, at(1.0))] }
            }
        };
        self.out.push(match paint {
            Paint::Solid(color) => Prim::Poly { rings: vec![ring], color },
            paint => Prim::Area { rings: vec![ring], paint },
        });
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

    /// 一枚线描图标（干净的墨线，doodle.rs），左上角 at、边长 size、线宽 width（都是屏幕像素）；tint 是淡彩层的颜色（没有就不画）。名字不在主题里就不画。
    #[allow(clippy::too_many_arguments)]
    pub fn doodle(&mut self, name: &str, at: Point, size: f32, ink: Rgba, paper: Rgba, tint: Option<Rgba>, width: f32) {
        let Some(d) = self.doodles.get(name) else { return };
        if self.dry || size < 1.0 {
            return;
        }
        let ink = doodle::Ink { ink: self.fade(ink), paper: self.fade(paper), tint: tint.map(|t| self.fade(t)), width };
        doodle::paint(self.out, d, at, size, &ink);
    }

    /// 文字：x, y 是左上角（居中时 x 是中线），max_w 是像素。返回占用的高度（像素）。
    #[allow(clippy::too_many_arguments)]
    pub fn text(&mut self, s: &str, ts: &TextStyle, x: f32, y: f32, max_w: f32, align: Align, max_lines: f32) -> f32 {
        self.styled(s, &[], ts, x, y, max_w, align, max_lines)
    }

    /// 节点标题要画出来的字：空的换成主题的"无标题"（量宽、排版也量这个）。
    pub fn shown<'s>(&self, title: &'s str) -> &'s str
    where
        'a: 's,
    {
        self.theme.shown_title(title).0
    }

    /// 画节点标题：同 text，空标题画灰的"无标题"（字样式的透明度乘主题系数）。
    #[allow(clippy::too_many_arguments)]
    pub fn title(&mut self, s: &str, ts: &TextStyle, x: f32, y: f32, max_w: f32, align: Align, max_lines: f32) -> f32 {
        let (shown, fade) = self.theme.shown_title(s);
        let ts = TextStyle { opacity: ts.opacity * fade, ..ts.clone() };
        self.text(shown, &ts, x, y, max_w, align, max_lines)
    }

    /// 带行内样式的文字：spans 是 s 里的字节范围，折行后换算到折好的字上。
    #[allow(clippy::too_many_arguments)]
    pub fn styled(&mut self, s: &str, spans: &[Span], ts: &TextStyle, x: f32, y: f32, max_w: f32, align: Align, max_lines: f32) -> f32 {
        let mut ignored = Vec::new();
        self.styled_links(s, spans, &[], ts, x, y, max_w, align, max_lines, &mut ignored)
    }

    /// 同 `styled`，同时在可见正文绘制时记录每个已解析双链的屏幕命中矩形（design/map.md 第 5 节）。
    #[allow(clippy::too_many_arguments)]
    pub fn styled_links(
        &mut self,
        s: &str,
        spans: &[Span],
        links: &[BodyLink],
        ts: &TextStyle,
        x: f32,
        y: f32,
        max_w: f32,
        align: Align,
        max_lines: f32,
        out_links: &mut Vec<(kb_domain::Id, Rect)>,
    ) -> f32 {
        let n = max_lines.round();
        if s.is_empty() || n <= 0.0 || max_w <= 0.0 {
            return 0.0;
        }
        let width = max_w / self.k;
        let lines = measure::wrap(s, ts.size, ts.tracking, width, n as usize);
        let lh = ts.line(self.k);
        let color = self.fade(text_color(ts));
        if !self.dry && !self.hide_text && color[3] > 0.0 {
            let font = if ts.font.0.is_empty() { self.font } else { ts.font.0 };
            let left = if align == Align::Center { x - max_w / 2.0 } else { x };
            let at = if spans.is_empty() && links.is_empty() { Vec::new() } else { line_map(s, &lines) };
            // 认出的关键词：字不变，下面一道淡墨（字色乘主题 [global] mention），和双链的字色下划线分开。
            let mark = text_color(ts).alpha8(self.opacity * self.theme.global.mention);
            let auto = links.iter().filter(|l| l.auto).map(|l| Span { range: l.range.clone(), bold: false, italic: false, underline: false, strike: false, mono: false, color: None, bg: None, line: Some(mark) });
            let all: Vec<Span> = spans.iter().cloned().chain(auto).collect();
            let mapped = if all.is_empty() { Vec::new() } else { rewrap_from(&at, &all) };
            if !links.is_empty() {
                for (row, ((orig_start, orig_len, _), line)) in at.iter().zip(lines.iter()).enumerate() {
                    let orig_end = orig_start + orig_len;
                    let lx = if align == Align::Center {
                        x - (measure::width(line, ts.size, ts.tracking) * self.k) / 2.0
                    } else {
                        x
                    };
                    let top = y + row as f32 * lh;
                    for link in links {
                        let Some(target) = link.node else { continue };
                        let a = link.range.start.max(*orig_start);
                        let b = link.range.end.min(orig_end);
                        if a >= b {
                            continue;
                        }
                        let pre_len = a - orig_start;
                        let seg_len = b - a;
                        if let (Some(pre), Some(seg)) = (line.get(..pre_len), line.get(pre_len..pre_len + seg_len)) {
                            let dx = measure::width(pre, ts.size, ts.tracking) * self.k;
                            let dw = measure::width(seg, ts.size, ts.tracking) * self.k;
                            if dw > 0.0 {
                                out_links.push((target, [lx + dx, top, lx + dx + dw, top + lh]));
                            }
                        }
                    }
                }
            }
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
                stroke: ts.stroke,
                tracking: ts.tracking,
                spans: mapped,
            }));
        }
        lines.len() as f32 * lh
    }
}

/// 每行在原文里的 (起始字节, 长度, 接好后的起始字节)。
fn line_map(s: &str, lines: &[String]) -> Vec<(usize, usize, usize)> {
    let mut at = Vec::with_capacity(lines.len());
    let (mut from, mut joined) = (0, 0);
    for l in lines {
        let core = if s[from..].contains(l.as_str()) { l.as_str() } else { l.strip_suffix('…').unwrap_or(l) };
        let start = s[from..].find(core).map_or(from, |i| from + i);
        at.push((start, core.len(), joined));
        from = start + core.len();
        joined += l.len() + 1;
    }
    at
}

/// 折行把原文切成几行（行尾空格去掉、可能截断补省略号）再用换行接起来：行内样式的字节范围跟着换算到接好的字上。
/// 每行是原文里按顺序的一截；落在被去掉的空格里的位置归到下一行的开头。
fn rewrap_from(at: &[(usize, usize, usize)], spans: &[Span]) -> Vec<Span> {
    let joined = at.last().map_or(0, |&(_, len, j)| j + len + 1);
    let map = |b: usize| at.iter().find(|&&(st, len, _)| b <= st + len).map_or(joined.saturating_sub(1), |&(st, len, j)| j + b.saturating_sub(st).min(len));
    spans.iter().map(|sp| Span { range: map(sp.range.start)..map(sp.range.end), ..sp.clone() }).filter(|sp| !sp.range.is_empty()).collect()
}
