//! 文字：kb-text 排版（parley），排好的字形按行拼成 vello 路径（字形轮廓在 glyphs.rs）。排版结果和拼好的行按（文字、字体、字号……、行内样式）缓存，
//! 白板缩放时只换 transform，不重排、不重拼；一帧没用到的丢掉。

use std::{
    collections::{HashMap, HashSet},
    hash::{DefaultHasher, Hash, Hasher},
};

use rayon::prelude::*;

use kb_scene::draw::{Align, Text};
use kb_text::{
    Ink, Span, Style,
    parley::{Layout, PositionedLayoutItem},
};
use vello::{
    FontEmbolden, Scene,
    kurbo::{Affine, Diagonal2, Join, Line, Rect, RoundedRect, Stroke},
    low_level::vello_encoding::DrawColor,
    peniko::{Color, Fill},
};

use crate::{
    crew::crew,
    glyphs::{Face, Fresh, Glyphs, Local, Outlines},
};

/// 字体没有粗体、斜体时 parley 报"合成"：粗体把轮廓往外扩，总共加粗 1/24 em（FreeType FT_GlyphSlot_Embolden 的量），每边一半。
const SYNTH_BOLD: f64 = 1.0 / 48.0;

/// 缓存键：（文字、字体、数字（含字距、描边）、对齐、行内样式）预先哈希成一个 u64，查表不用为键拷字符串。64 位撞上的概率可以忽略。
/// 字号、排版宽按 `snap` 后的值进键：白板一路缩放时它们是屏上像素除回缩放倍数算出来的，每帧差几位浮点尾数，
/// 按原值当键几乎每帧都不中，一屏几百段字每帧重排、重拼。描边进键是因为拼好的行里字形已按它外扩。
fn digest(t: &Text) -> u64 {
    let mut h = DefaultHasher::new();
    (&t.text, &t.font, [snap(t.size), t.weight, t.line_height, t.tracking, snap_up(t.max_width), t.stroke].map(f32::to_bits), t.align == Align::Center, &t.spans).hash(&mut h);
    h.finish()
}

/// 丢掉 f32 尾数的低 10 位（相对差约 1/8000，屏上看不出），就近取。同一个数缩放来回算出的几个近值落到同一格。
fn snap(v: f32) -> f32 {
    f32::from_bits((v.to_bits() + 0x200) & !0x3ff)
}

/// 同 `snap`，只往大取：排版宽不能比 kb-scene 折行时用的宽窄，否则折好的行会被 parley 再折一次。无穷大不变。
fn snap_up(v: f32) -> f32 {
    if v.is_finite() { f32::from_bits((v.to_bits() + 0x3ff) & !0x3ff) } else { v }
}

/// draw::Text 的排版参数。编辑页（kb-app）点字、放光标也按这一份排，和画出来的一致；字号、排版宽和缓存键同一份取整（`snap`）。
pub fn style<'a>(t: &'a Text, spans: &'a [Span]) -> Style<'a> {
    Style { text: &t.text, font: &t.font, size: snap(t.size), weight: t.weight, line_height: t.line_height, tracking: t.tracking, max_width: snap_up(t.max_width), center: t.align == Align::Center, spans }
}

/// draw 的行内样式换成 kb-text 的（两边各在自己的层，字段一样）。
pub fn spans(t: &Text) -> Vec<Span> {
    t.spans.iter().map(|s| Span { range: s.range.clone(), bold: s.bold, italic: s.italic, underline: s.underline, strike: s.strike, mono: s.mono, color: s.color, bg: s.bg, line: s.line }).collect()
}

/// 一段字拼好的行。
struct Laid {
    rows: Vec<Row>,
    last: u64,
}

/// 拼好的一行：排版单位里的一段场景（字形、行内底色、下划线、删除线），画时整段贴上、乘这次的变换。
struct Row {
    /// 行框外扩一个行高（盖住冒出行框的字形、加粗外扩和下划线），屏外剔除用。
    rect: Rect,
    scene: Scene,
    /// scene 里用整段字色的那几笔颜色字在 draw_data 里的下标：字色（淡入淡出时每帧在变）不进缓存，贴上后改这几个字。
    whole: Vec<usize>,
}

/// 字体和量字、编辑是同一批（kb-text fonts::context）；排版都在排字线程上（crew.rs）。
/// 按帧号做宽容保留（180 帧未用才清，并设上限 4096），切页、最小化还原、放大窗口或来回平移时不会整片冷重排。
#[derive(Default)]
pub struct TextCache {
    /// 这一帧的屏幕（像素）：整行落在屏外的不贴。
    screen: Rect,
    glyphs: Glyphs,
    cache: HashMap<u64, Laid>,
    frame: u64,
}

const KEEP_FRAMES: u64 = 180;
const MAX_ENTRIES: usize = 4096;


impl TextCache {
    /// 一帧开画前：这一帧的字里缓存没有的，交给排字线程（crew.rs）一起排版、拼行，放回缓存，画时就都中了。
    /// 跳到新位置、放大进框的第一帧一下冒出一两百段新字，在界面线程上一段段排要七八毫秒；分下去这一帧照样画全，不拖到下一帧。
    /// 缺的字形各线程到一张共用的表里取（glyphs.rs `Fresh`，同一个字形只取一次），排完收进字形缓存。
    pub fn prepare<'a>(&mut self, texts: impl Iterator<Item = &'a Text>) {
        let mut seen = HashSet::new();
        let todo: Vec<(u64, &Text)> = texts.map(|t| (digest(t), t)).filter(|(d, _)| !self.cache.contains_key(d) && seen.insert(*d)).collect();
        if todo.is_empty() {
            return;
        }
        let (crew, frame) = (crew(), self.frame);
        let fresh = Fresh::default();
        let shared = &self.glyphs;
        let laid: Vec<(u64, Laid)> = crew.run(|| {
            todo.par_iter()
                .map_init(
                    || Local::new(shared, &fresh),
                    |local, &(d, t)| {
                        let layout = crew.set().layout(&style(t, &spans(t)));
                        let rows = rows(&layout, t, local);
                        (d, Laid { rows, last: frame })
                    },
                )
                .collect()
        });
        self.glyphs.absorb(fresh);
        self.cache.extend(laid);
    }

    /// base 是外面一组图元的变换（歪着贴的卡），字形跟着整组转。
    pub fn draw(&mut self, scene: &mut Scene, t: &Text, base: Affine) {
        let d = digest(t);
        // renderer 开画前已对整帧调过 `prepare`，这里一般都中；单独画的字（没先 prepare）也走同一条路排。
        if !self.cache.contains_key(&d) {
            self.prepare(std::iter::once(t));
        }
        let Some(laid) = self.cache.get_mut(&d) else { return };
        laid.last = self.frame;
        let transform = base * Affine::translate((t.origin[0] as f64, t.origin[1] as f64)) * Affine::scale(t.scale as f64);
        let whole = DrawColor::from(Color::new(t.color)).rgba;
        for row in laid.rows.iter().take(t.max_lines as usize) {
            // 整行在屏外就不贴：卡片挑选（walk）按卡不按行，长正文、半露在屏边的卡有不少行在屏外。
            if transform.transform_rect_bbox(row.rect).intersect(self.screen).is_zero_area() {
                continue;
            }
            let at = scene.encoding().draw_data.len();
            scene.append(&row.scene, Some(transform));
            let data = &mut scene.encoding_mut().draw_data;
            for &i in &row.whole {
                data[at + i] = whole;
            }
        }
    }

    /// 一帧开始：屏幕多大（像素）。
    pub fn begin(&mut self, size: [u32; 2]) {
        self.screen = Rect::new(0.0, 0.0, f64::from(size[0]), f64::from(size[1]));
    }

    /// 一帧结束：推进帧号，丢掉很久没用到的排版和字形；条目太多时只留最近用到的。
    pub fn sweep(&mut self) {
        let frame = self.frame;
        self.frame = frame.wrapping_add(1);
        self.glyphs.sweep();
        let cutoff = frame.saturating_sub(KEEP_FRAMES);
        self.cache.retain(|_, l| l.last >= cutoff);
        if self.cache.len() > MAX_ENTRIES {
            let mut stamps: Vec<u64> = self.cache.values().map(|l| l.last).collect();
            stamps.sort_unstable();
            let keep_from = stamps[stamps.len() - MAX_ENTRIES];
            self.cache.retain(|_, l| l.last >= keep_from);
        }
    }
}

/// 把排好的字按行拼成场景（排版单位，原点是排版框左上角）。字色没另给的笔先用占位色画，下标记进 `whole`，画时换成那一帧的字色。
fn rows(layout: &Layout<Ink>, t: &Text, glyphs: &mut impl Outlines) -> Vec<Row> {
    layout
        .lines()
        .map(|line| {
            let m = line.metrics();
            let pad = f64::from(m.line_height);
            let rect = Rect::new(f64::from(m.inline_min_coord) - pad, f64::from(m.block_min_coord) - pad, f64::from(m.inline_max_coord) + pad, f64::from(m.block_max_coord) + pad);
            let mut row = Row { rect, scene: Scene::new(), whole: Vec::new() };
            for item in line.items() {
                let PositionedLayoutItem::GlyphRun(run) = item else { continue };
                let r = run.run();
                // 另用颜色的一段（露出的 Markdown 符号、删除线）和行内底色胶囊（行内代码）。None = 整段字色。
                let ink = run.style().brush;
                let fixed = ink.fg.map(|[r, g, b, a]| Color::from_rgba8(r, g, b, a));
                if let Some([r0, g0, b0, a0]) = ink.bg {
                    let fm = r.font_metrics();
                    let fs = f64::from(r.font_size());
                    let pad = fs * 0.16;
                    let top = f64::from(run.baseline() - fm.ascent) - pad * 0.35;
                    let bot = f64::from(run.baseline() + fm.descent) + pad * 0.35;
                    let rr = RoundedRect::new(f64::from(run.offset()) - pad, top, f64::from(run.offset() + run.advance()) + pad, bot, fs * 0.22);
                    row.scene.fill(Fill::NonZero, Affine::IDENTITY, Color::from_rgba8(r0, g0, b0, a0), None, &rr);
                }
                // 手写加粗：字形轮廓往外扩半个 stroke（圆角接头），和"填充后同色描一圈 stroke 宽"是同一个外形，扩好的轮廓按字形缓存。
                // 宽是排版单位，变换里已乘 scale，所以跟着白板缩放；排版宽度不变。
                let synth = r.synthesis();
                let grow = f64::from(t.stroke) / 2.0 + if synth.embolden() { f64::from(r.font_size()) * SYNTH_BOLD } else { 0.0 };
                // parley 的 NormalizedCoord 是 i16 的包装，取轮廓要裸 i16（architecture.md 第 1 节）。可变字体才有，平时为空。
                let coords: Vec<i16> = r.normalized_coords().iter().map(|c| c.to_bits()).collect();
                let face = Face {
                    font: r.font(),
                    size: r.font_size(),
                    embolden: FontEmbolden::new(Diagonal2::new(grow, grow)).with_join(Join::Round),
                    skew: synth.skew().map(|deg| Affine::skew(f64::from(deg).to_radians().tan(), 0.0)),
                    coords: &coords,
                };
                // 字形按字体单位存（glyphs.rs），贴时缩到字号、挪到字形的位置。
                let Some(k) = face.scale() else { continue };
                for g in run.positioned_glyphs() {
                    let Some(shape) = glyphs.get(&face, k, g.id) else { continue };
                    let at = row.scene.encoding().draw_data.len();
                    row.scene.append(shape, Some(Affine::translate((f64::from(g.x), f64::from(g.y))) * Affine::scale(k)));
                    row.paint(at, fixed);
                }
                // 下划线（双链、链接）：字体自己的下划线位置和粗细，同字色（做法同 parley 的 vello_editor 示例）。
                if let Some(u) = &run.style().underline {
                    let fm = r.font_metrics();
                    let (offset, size) = (u.offset.unwrap_or(fm.underline_offset), u.size.unwrap_or(fm.underline_size));
                    let y = f64::from(run.baseline() - offset + size / 2.0);
                    // 下划线的笔没另给就是这段字的笔（parley 的默认）：自动链接的淡墨，或同字色。
                    let color = u.brush.fg.map(|[r, g, b, a]| Color::from_rgba8(r, g, b, a)).or(fixed);
                    row.line(run.offset(), run.advance(), y, size, color);
                }
                // 删除线（`~~字~~`）：字体自己的删除线位置和粗细。
                if let Some(st) = &run.style().strikethrough {
                    let fm = r.font_metrics();
                    let (offset, size) = (st.offset.unwrap_or(fm.strikethrough_offset), st.size.unwrap_or(fm.strikethrough_size));
                    row.line(run.offset(), run.advance(), f64::from(run.baseline() - offset), size, fixed);
                }
            }
            row
        })
        .collect()
}

impl Row {
    /// 刚画进去的那一笔（颜色字在 draw_data 的 at 处）定颜色：另给了就写死，没给就记下，画时换成整段字色。
    fn paint(&mut self, at: usize, color: Option<Color>) {
        let data = &mut self.scene.encoding_mut().draw_data;
        if data.len() != at + 1 {
            return;
        }
        match color {
            Some(c) => data[at] = DrawColor::from(c).rgba,
            None => self.whole.push(at),
        }
    }

    /// 一道横线（下划线、删除线），从 x 起 w 长，粗 size，中线在 y。
    fn line(&mut self, x: f32, w: f32, y: f64, size: f32, color: Option<Color>) {
        let at = self.scene.encoding().draw_data.len();
        let (x0, x1) = (f64::from(x), f64::from(x + w));
        self.scene.stroke(&Stroke::new(f64::from(size)), Affine::IDENTITY, Color::BLACK, None, &Line::new((x0, y), (x1, y)));
        self.paint(at, color);
    }
}

