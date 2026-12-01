//! 文字：kb-text 排版（parley），排好的字形交给 vello。排版结果按（文字、字体、字号……、行内样式）缓存，
//! 白板缩放时只换 transform，不重排；一帧没用到的排版结果丢掉。

use std::{
    collections::HashMap,
    hash::{DefaultHasher, Hash, Hasher},
};

use kb_scene::draw::{Align, Text};
use kb_text::{
    Ink, Span, Style, Typesetter,
    parley::{Layout, PositionedLayoutItem},
};
use vello::{
    FontEmbolden, Glyph, Scene,
    kurbo::{Affine, Diagonal2, Join, Line, RoundedRect, Stroke},
    peniko::{Color, Fill},
};

/// 字体没有粗体、斜体时 parley 报"合成"：粗体把轮廓往外扩，总共加粗 1/24 em（FreeType FT_GlyphSlot_Embolden 的量），每边一半。
const SYNTH_BOLD: f64 = 1.0 / 48.0;

/// 缓存键：（文字、字体、数字（含字距）、对齐、行内样式）预先哈希成一个 u64，查表不用为键拷字符串。64 位撞上的概率可以忽略。
fn digest(t: &Text) -> u64 {
    let mut h = DefaultHasher::new();
    (&t.text, &t.font, [t.size, t.weight, t.line_height, t.tracking, t.max_width].map(f32::to_bits), t.align == Align::Center, &t.spans).hash(&mut h);
    h.finish()
}

/// draw::Text 的排版参数。编辑页（kb-app）点字、放光标也按这一份排，和画出来的一致。
pub fn style<'a>(t: &'a Text, spans: &'a [Span]) -> Style<'a> {
    Style { text: &t.text, font: &t.font, size: t.size, weight: t.weight, line_height: t.line_height, tracking: t.tracking, max_width: t.max_width, center: t.align == Align::Center, spans }
}

/// draw 的行内样式换成 kb-text 的（两边各在自己的层，字段一样）。
pub fn spans(t: &Text) -> Vec<Span> {
    t.spans.iter().map(|s| Span { range: s.range.clone(), bold: s.bold, italic: s.italic, underline: s.underline, strike: s.strike, mono: s.mono, color: s.color, bg: s.bg, line: s.line }).collect()
}

/// 字体和量字、编辑是同一批（kb-text fonts::context）。
/// 按帧号做宽容保留（180 帧未用才清，并设上限 4096），切页、最小化还原、放大窗口或来回平移时不会整片冷重排。
#[derive(Default)]
pub struct TextCache {
    set: Typesetter,
    cache: HashMap<u64, (Layout<Ink>, u64)>,
    frame: u64,
}

const KEEP_FRAMES: u64 = 180;
const MAX_ENTRIES: usize = 4096;

impl TextCache {
    /// base 是外面一组图元的变换（歪着贴的卡），字形跟着整组转。
    pub fn draw(&mut self, scene: &mut Scene, t: &Text, base: Affine) {
        let set = &mut self.set;
        let frame = self.frame;
        let entry = self.cache.entry(digest(t)).or_insert_with(|| (set.layout(&style(t, &spans(t))), frame));
        entry.1 = frame;
        let transform = base * Affine::translate((t.origin[0] as f64, t.origin[1] as f64)) * Affine::scale(t.scale as f64);
        let whole = Color::new(t.color);
        for line in entry.0.lines().take(t.max_lines as usize) {
            for item in line.items() {
                let PositionedLayoutItem::GlyphRun(run) = item else { continue };
                let r = run.run();
                // 另用颜色的一段（露出的 Markdown 符号、删除线）和行内底色胶囊（行内代码）。
                let ink = run.style().brush;
                let color = ink.fg.map_or(whole, |[r, g, b, a]| Color::from_rgba8(r, g, b, a));
                if let Some([r0, g0, b0, a0]) = ink.bg {
                    let m = r.font_metrics();
                    let fs = f64::from(r.font_size());
                    let pad = fs * 0.16;
                    let top = f64::from(run.baseline() - m.ascent) - pad * 0.35;
                    let bot = f64::from(run.baseline() + m.descent) + pad * 0.35;
                    let rr = RoundedRect::new(f64::from(run.offset()) - pad, top, f64::from(run.offset() + run.advance()) + pad, bot, fs * 0.22);
                    scene.fill(Fill::NonZero, transform, Color::from_rgba8(r0, g0, b0, a0), None, &rr);
                }
                // parley 的 NormalizedCoord 是 i16 的包装，vello 要裸 i16（plan.md 第 1 节）。可变字体才有，平时为空。
                let coords: Vec<i16> = r.normalized_coords().iter().map(|c| c.to_bits()).collect();
                let glyphs = || run.positioned_glyphs().map(|g| Glyph { id: g.id, x: g.x, y: g.y });
                // 手写加粗：字形轮廓往外扩半个 stroke（圆角接头），和"填充后同色描一圈 stroke 宽"是同一个外形。
                // 扩好的轮廓由 vello 按（字形、字号、扩多少）缓存，每帧只画一遍填充；描一圈要每帧在 GPU 上展开描边、字形多画一遍，
                // 远看一屏几千个小字时是缩到全景那一段的大头。宽是排版单位，transform 里已乘 scale，所以跟着白板缩放；排版宽度不变。
                let synth = r.synthesis();
                let grow = f64::from(t.stroke) / 2.0 + if synth.embolden() { f64::from(r.font_size()) * SYNTH_BOLD } else { 0.0 };
                let bold = FontEmbolden::new(Diagonal2::new(grow, grow)).with_join(Join::Round);
                let skew = synth.skew().map(|deg| Affine::skew(f64::from(deg).to_radians().tan(), 0.0));
                scene.draw_glyphs(r.font()).font_size(r.font_size()).font_embolden(bold).transform(transform).glyph_transform(skew).normalized_coords(&coords).brush(color).draw(Fill::NonZero, glyphs());
                // 下划线（双链、链接）：字体自己的下划线位置和粗细，同字色（做法同 parley 的 vello_editor 示例）。
                if let Some(u) = &run.style().underline {
                    let m = r.font_metrics();
                    let (offset, size) = (u.offset.unwrap_or(m.underline_offset), u.size.unwrap_or(m.underline_size));
                    let y = f64::from(run.baseline() - offset + size / 2.0);
                    let (x0, x1) = (f64::from(run.offset()), f64::from(run.offset() + run.advance()));
                    // 下划线的笔没另给就是这段字的笔（parley 的默认），所以取它的颜色即可：自动链接的淡墨，或同字色。
                    let ul = u.brush.fg.map_or(color, |[r, g, b, a]| Color::from_rgba8(r, g, b, a));
                    scene.stroke(&Stroke::new(f64::from(size)), transform, ul, None, &Line::new((x0, y), (x1, y)));
                }
                // 删除线（`~~字~~`）：字体自己的删除线位置和粗细。
                if let Some(st) = &run.style().strikethrough {
                    let m = r.font_metrics();
                    let (offset, size) = (st.offset.unwrap_or(m.strikethrough_offset), st.size.unwrap_or(m.strikethrough_size));
                    let y = f64::from(run.baseline() - offset);
                    let (x0, x1) = (f64::from(run.offset()), f64::from(run.offset() + run.advance()));
                    scene.stroke(&Stroke::new(f64::from(size)), transform, color, None, &Line::new((x0, y), (x1, y)));
                }
            }
        }
    }

    /// 一帧结束：推进帧号，丢掉很久没用到的排版；条目太多时只留最近用到的。
    pub fn sweep(&mut self) {
        let frame = self.frame;
        self.frame = frame.wrapping_add(1);
        let cutoff = frame.saturating_sub(KEEP_FRAMES);
        self.cache.retain(|_, (_, last)| *last >= cutoff);
        if self.cache.len() > MAX_ENTRIES {
            let mut stamps: Vec<u64> = self.cache.values().map(|(_, last)| *last).collect();
            stamps.sort_unstable();
            let keep_from = stamps[stamps.len() - MAX_ENTRIES];
            self.cache.retain(|_, (_, last)| *last >= keep_from);
        }
    }
}
