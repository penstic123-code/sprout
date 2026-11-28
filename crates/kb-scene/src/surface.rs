//! 面的材质纹样（主题 SurfaceStyle：框皮肤 [frame.look.*] 和卡面 [face.*] 共用这一份）：白板的笔槽、黑板和软木的木框、
//! 方格、横线、点阵、抬头线和页边线、颗粒。画在面色之上、面上的东西（卡、字）之下。只画，不判断。
//! 框（frame.rs open）、卡（sheet.rs paint，浮条里的小卡也走它）、浮条的区域样式胶囊都调这一个函数。
//!
//! 开销（主人定的"不卡"）：什么都没写的面第一句就回；线是几何线、屏幕像素宽，间距跟着纸缩放，所以一张纸上几条线只看纸多大、
//! 和缩放无关；屏上间距小于 legible 就淡掉，淡没了一个图元也不出（远看满屏的卡不出线）。只有线的面不裁剪：贴着圆角的那几条
//! 按圆角收短（为什么：每张卡一次裁剪就是一层，满屏方格纸卡会多出几十层）；颗粒、点阵、托盘、木框是铺满的面，才裁进圆角。
//! 颗粒和点阵用渲染器缓存的平铺图（draw::Tile），不逐点出图元。

use kb_theme::SurfaceStyle;

use crate::draw::{Paint, Prim, Rect, Tile};

/// 纹样的量法：unit 是一个纹样长度单位多少屏幕像素（框 = 样式单位 × 缩放；卡 = 一行正文的行高），
/// origin 是 top、head、margin 和格子相位从哪儿量起（横线、方格的横线、点阵都从 origin + top 那一行起，往上往下铺满）（离面左上角的屏幕像素：框是 0，卡是内边距）。
#[derive(Clone, Copy)]
pub struct Ruler {
    pub unit: f32,
    pub origin: [f32; 2],
}

/// rect、shape = [圆角, 角形]（屏幕物理像素）是面的形状；dpr 是系统缩放，o 是整体透明度。
/// 缩小时方格 / 横线 / 点阵按 2 的幂次平滑倍增间距（多尺度八度过渡），确保白板和卡片略缩图始终保持原本纸面纹路不消失，同时控制单面线条数量上限。
pub fn paint(out: &mut Vec<Prim>, rect: Rect, [radius, corner]: [f32; 2], s: &SurfaceStyle, ruler: Ruler, dpr: f32, o: f32) {
    if s.is_plain() || o <= 0.0 || dpr <= 0.0 {
        return;
    }
    let [x0, y0, x1, y1] = rect;
    let (rw, rh) = (x1 - x0, y1 - y0);
    if rw <= 0.0 || rh <= 0.0 {
        return;
    }
    let Ruler { unit, origin: [ox, oy] } = ruler;
    // 最小可读屏上间距（物理像素）；面本身短边不足两倍该间距时平滑退隐，免得几像素的小点被线条糊满。
    let min_px = if s.legible > 0.0 { s.legible * dpr } else { 2.0 * dpr };
    let room = (rw.min(rh) / min_px - 1.0).clamp(0.0, 1.0);
    let grain = s.grain > 0.0 && s.grain_ink.0[3] > 0.0;
    let dots_oct = if s.dots > 0.0 && room > 0.0 { octave(s.dots * unit, min_px) } else { None };
    let clip = grain || dots_oct.is_some() || s.tray > 0.0 || s.rim > 0.0;
    if clip {
        out.push(Prim::Clip { rect, radius, corner });
    }
    let whole = || vec![vec![[x0, y0], [x1, y0], [x1, y1], [x0, y1]]];
    if grain {
        out.push(Prim::Area { rings: whole(), paint: Paint::Tile { tile: Tile::Grain(s.grain), color: s.grain_ink.alpha(o), anchor: [x0, y0], scale: dpr } });
    }
    if let Some((fine, coarse, t)) = dots_oct {
        // 点阵按多尺度八度交叉淡化：缩小时平滑过渡到 2x 间距，始终保留点阵纹理而不突然消失。
        let paint_dots = |out: &mut Vec<Prim>, step: f32, alpha: f32| {
            let color = s.ink.alpha(o * room * alpha);
            if color[3] <= 0.0 {
                return;
            }
            let n = step.round().max(2.0);
            let anchor = [x0 + ox - n / 2.0, y0 + oy + s.top * unit - n / 2.0];
            out.push(Prim::Area { rings: whole(), paint: Paint::Tile { tile: Tile::DotGrid(n), color, anchor, scale: 1.0 } });
        };
        if let Some(cg) = coarse {
            paint_dots(out, cg, 1.0 - t);
            paint_dots(out, fine, t);
        } else {
            paint_dots(out, fine, 1.0);
        }
    }
    let bottom = (y1 - s.tray * unit).max(y0);
    // 只有线时不裁剪：横线在圆角那一截按圆收短，竖线在上下圆角处同样收短（角形是超椭圆，按圆算差不到半个像素，线又淡）。
    let r = if clip { 0.0 } else { radius };
    let width = s.width * dpr;
    let line = |out: &mut Vec<Prim>, a: [f32; 2], b: [f32; 2], c: [f32; 4]| out.push(Prim::Line { points: vec![a, b], color: c, width });
    let across = |y: f32| inset(r, (y - y0).min(y1 - y));
    let down = |x: f32| inset(r, (x - x0).min(x1 - x));
    if s.grid > 0.0
        && room > 0.0
        && let Some((fine, coarse, t)) = octave(s.grid * unit, min_px)
    {
        let paint_grid = |out: &mut Vec<Prim>, start_x: f32, start_y: f32, g: f32, alpha: f32| {
            let c = s.ink.alpha(o * room * alpha);
            if c[3] <= 0.0 {
                return;
            }
            for x in steps(start_x, g, x0, x1) {
                let d = down(x);
                line(out, [x, y0 + d], [x, bottom - d], c);
            }
            for y in steps(start_y, g, y0, bottom) {
                let d = across(y);
                line(out, [x0 + d, y], [x1 - d, y], c);
            }
        };
        let (sx, sy) = (x0 + ox, y0 + oy + s.top * unit);
        if let Some(cg) = coarse {
            paint_grid(out, sx, sy, cg, 1.0);
            paint_grid(out, sx + fine, sy + fine, cg, t);
        } else {
            paint_grid(out, sx, sy, fine, 1.0);
        }
    }
    if s.lines > 0.0
        && room > 0.0
        && let Some((fine, coarse, t)) = octave(s.lines * unit, min_px)
    {
        let paint_lines = |out: &mut Vec<Prim>, start_y: f32, g: f32, alpha: f32| {
            let c = s.ink.alpha(o * room * alpha);
            if c[3] <= 0.0 {
                return;
            }
            for y in steps_from(start_y, g, y0, bottom) {
                let d = across(y);
                line(out, [x0 + d, y], [x1 - d, y], c);
            }
        };
        let sy = y0 + oy + s.top * unit;
        if let Some(cg) = coarse {
            paint_lines(out, sy, cg, 1.0);
            paint_lines(out, sy + fine, cg, t);
        } else {
            paint_lines(out, sy, fine, 1.0);
        }
    }
    // 抬头线和页边线不按间距淡：各只有一条，远看也是这张纸的记号（落在面内才画）。
    if s.head > 0.0 {
        let y = y0 + oy + s.head * unit;
        if y > y0 && y < bottom {
            let d = across(y);
            line(out, [x0 + d, y], [x1 - d, y], s.accent.alpha(o));
        }
    }
    if s.margin > 0.0 {
        let x = x0 + ox + s.margin * unit;
        if x > x0 && x < x1 {
            let d = down(x);
            line(out, [x, y0 + d], [x, bottom - d], s.accent.alpha(o));
        }
    }
    if s.tray > 0.0 {
        out.push(Prim::Fill { rect: [x0, bottom, x1, y1], radius: 0.0, corner: 1.0, color: s.tray_fill.alpha(o) });
        line(out, [x0, bottom], [x1, bottom], s.tray_lip.alpha(o));
    }
    if s.rim > 0.0 {
        // 木框：四条贴边的面，外角由裁剪修圆，里角是直角（真的木框就是这样拼的）。
        let (w, c) = (s.rim * unit, s.rim_fill.alpha(o));
        for rect in [[x0, y0, x1, y0 + w], [x0, y1 - w, x1, y1], [x0, y0 + w, x0 + w, y1 - w], [x1 - w, y0 + w, x1, y1 - w]] {
            out.push(Prim::Fill { rect, radius: 0.0, corner: 1.0, color: c });
        }
    }
    if clip {
        out.push(Prim::Unclip);
    }
}

/// 单轴最多画这么多条线：防止异常大矩形导致无界线条爆发。
const MAX_LINES: usize = 512;

/// 多尺度八度步距：原间距 `raw` 大于等于 `2 * min_px` 时按原间距单层画；更小时按 2 的幂次倍增到 `[min_px, 2 * min_px)`，
/// 返回 `(细间距, Some(粗间距), 细层透明度 0..1)`，缩放跨八度边界时 C0 连续无跳变。
fn octave(raw: f32, min_px: f32) -> Option<(f32, Option<f32>, f32)> {
    if !raw.is_finite() || raw <= 0.0 || !min_px.is_finite() || min_px <= 0.0 {
        return None;
    }
    if raw >= min_px * 2.0 {
        return Some((raw, None, 1.0));
    }
    let mut fine = raw;
    let mut guard = 0usize;
    while fine < min_px && guard < 32 {
        fine *= 2.0;
        guard += 1;
    }
    let t = ((fine - min_px) / min_px).clamp(0.0, 1.0);
    Some((fine, Some(fine * 2.0), t))
}

/// 浮条胶囊里的小样（卡面一排、区域样式一排）：胶囊只有二十来个像素高，按真比例画只剩一条线或什么都没有。
/// 所以纹样按"刚好全显"的密度画（最细的那种间距 = 两倍 legible），抬头那一截留白收掉（抬头线落在上沿附近、横线紧跟在下面），
/// 一眼看得出是哪种纸；没有格线的面（白板、黑板、软木）按 fallback（屏幕像素每单位，同小卡的缩小倍数）画托盘、木框、颗粒。
pub fn swatch(out: &mut Vec<Prim>, rect: Rect, shape: [f32; 2], s: &SurfaceStyle, fallback: f32, dpr: f32, o: f32) {
    let finest = [s.grid, s.lines, s.dots].into_iter().filter(|g| *g > 0.0).fold(f32::INFINITY, f32::min);
    let unit = if finest.is_finite() { 2.0 * s.legible * dpr / finest } else { fallback };
    let gap = if finest.is_finite() { finest } else { 0.0 };
    let head = if s.head > 0.0 { gap / 2.0 } else { 0.0 };
    let top = if s.head > 0.0 { head + gap } else { gap / 2.0 };
    let mini = SurfaceStyle { head, top, ..*s };
    paint(out, rect, shape, &mini, Ruler { unit, origin: [0.0; 2] }, dpr, o);
}

/// 从 start 起每隔 g 一条，落在 (lo, hi) 里的（往前也补满：格子的相位在内容区，纸边那一截照样有格）。
fn steps(start: f32, g: f32, lo: f32, hi: f32) -> impl Iterator<Item = f32> {
    let valid = g.is_finite() && g > 0.0 && lo < hi;
    let first = if valid {
        let f = start - ((start - lo) / g).floor() * g;
        if f <= lo { f + g } else { f }
    } else {
        hi
    };
    (0..MAX_LINES).map(move |i| first + i as f32 * g).take_while(move |&v| valid && v < hi)
}

/// 从 start 起往后每隔 g 一条，只取落在 `[lo, hi)` 里的（不往 start 之前补，横线纸抬头上方保持留白；O(1) 跳过 lo 之前的屏外行）。
fn steps_from(start: f32, g: f32, lo: f32, hi: f32) -> impl Iterator<Item = f32> {
    let valid = g.is_finite() && g > 0.0 && lo < hi;
    let first = if valid {
        if start < lo { start + ((lo - start) / g).ceil() * g } else { start }
    } else {
        hi
    };
    (0..MAX_LINES).map(move |i| first + i as f32 * g).take_while(move |&v| valid && v < hi)
}

/// 半径 r 的圆角里，离边 d 处的一条线两头要收多少（d ≥ r 不收）。
fn inset(r: f32, d: f32) -> f32 {
    if d >= r {
        return 0.0;
    }
    let t = r - d.max(0.0);
    r - (r * r - t * t).max(0.0).sqrt()
}
