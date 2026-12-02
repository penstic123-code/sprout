//! 一段字怎么排：字体、字号、字重、行高、折行宽、对齐，加上几段行内样式（加粗、斜体、下划线）。
//! 画字（kb-render）、量字（Measurer）、编辑页的命中和光标（field.rs）都调这里的 `layout`，排版只有一份。

use std::{
    collections::HashMap,
    hash::{DefaultHasher, Hash, Hasher},
    ops::Range,
    sync::Arc,
};

use parley::{Alignment, AlignmentOptions, FontContext, FontFamily, FontStyle, FontWeight, Layout, LayoutContext, LineHeight, OverflowWrap, StyleProperty};

/// 一段行内样式：原文里的字节范围和装饰（加粗、斜体、下划线、删除线、等宽、文字色、底色胶囊）。
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct Span {
    pub range: Range<usize>,
    pub bold: bool,
    pub italic: bool,
    pub underline: bool,
    pub strike: bool,
    pub mono: bool,
    /// 这段字另用的颜色（sRGB 8 位，含透明度）：编辑页露出的 Markdown 符号画淡。None = 用整段的字色。
    pub color: Option<[u8; 4]>,
    /// 这段字背后的柔底色（如行内代码胶囊）。None = 无底色。
    pub bg: Option<[u8; 4]>,
    /// 另用颜色的下划线（自动链接的淡墨一道）。None = 没有。
    pub line: Option<[u8; 4]>,
}

/// 排版结果里每段字带的"笔"：另用的字色和背景底色，kb-render 画字形时取。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub struct Ink {
    pub fg: Option<[u8; 4]>,
    pub bg: Option<[u8; 4]>,
}

const MONO_FONT: &str = "'JetBrains Mono', Consolas, 'Microsoft YaHei UI', monospace";

/// 排一段字要的全部参数（排版单位；画的时候整体再乘缩放）。
#[derive(Clone, Copy, Debug)]
pub struct Style<'a> {
    pub text: &'a str,
    pub font: &'a str,
    pub size: f32,
    pub weight: f32,
    pub line_height: f32,
    /// 字距（em）：每个字后多出 tracking × size（restyle-v3.md 2.5）。
    pub tracking: f32,
    pub max_width: f32,
    pub center: bool,
    pub spans: &'a [Span],
}

/// 字体库 + parley 的排版上下文。字体库注册一次很贵，所以画字、量字、编辑各持有一个、反复用。
/// 字体都从 fonts::context 来（自带的 + fonts::install 装好的用户字体），画字、量字、编辑拿到的是同一批，排出来才一致。
pub struct Typesetter {
    fonts: FontContext,
    layouts: LayoutContext<Ink>,
}

impl Default for Typesetter {
    fn default() -> Self {
        Self { fonts: crate::fonts::context(), layouts: LayoutContext::new() }
    }
}

impl Typesetter {
    /// 再要一个排版器给别的线程用（kb-render 把一帧里的新字分给几个线程一起排）。字体库照抄这一个，不重新扫系统字体；
    /// 字体文件缓存改成各份共用：同一个字体文件只读一份，字体数据是同一个，按字体数据认字体的字形缓存（kb-render glyphs.rs）各线程能共用。
    pub fn fork(&mut self) -> Typesetter {
        self.fonts.source_cache.make_shared();
        Self { fonts: self.fonts.clone(), layouts: LayoutContext::new() }
    }

    pub fn layout(&mut self, s: &Style) -> Layout<Ink> {
        let mut b = self.layouts.ranged_builder(&mut self.fonts, s.text, 1.0, true);
        b.push_default(StyleProperty::FontFamily(FontFamily::from(s.font)));
        b.push_default(StyleProperty::FontSize(s.size));
        b.push_default(StyleProperty::FontWeight(FontWeight::new(s.weight)));
        b.push_default(StyleProperty::LineHeight(LineHeight::FontSizeRelative(s.line_height)));
        if s.tracking != 0.0 {
            b.push_default(StyleProperty::LetterSpacing(s.tracking * s.size));
        }
        // 一个词（一长串数字、网址）比一行还宽时在任意字之间断开（CSS overflow-wrap: anywhere），不伸出纸边。
        // 只在整行放不下这个词时才断，平常照旧在空格、中文字之间断；光标、选区、点字都走这份排版，跟着新断点走。
        b.push_default(StyleProperty::OverflowWrap(OverflowWrap::Anywhere));
        for sp in s.spans {
            if sp.bold {
                // PB Kai 只有 400 / 500 两档静态字重，fontique 要求目标字重比匹配字重高 > 200 才触发合成加粗；
                // 用 EXTRA_BOLD(800) 能让 500 档的 PB Kai 触发合成加粗，而 600/700 真粗体字体（差 ≤ 200）不受影响。
                b.push(StyleProperty::FontWeight(FontWeight::EXTRA_BOLD), sp.range.clone());
            }
            if sp.italic {
                b.push(StyleProperty::FontStyle(FontStyle::Italic), sp.range.clone());
            }
            if sp.underline || sp.line.is_some() {
                b.push(StyleProperty::Underline(true), sp.range.clone());
            }
            if sp.line.is_some() {
                b.push(StyleProperty::UnderlineBrush(Some(Ink { fg: sp.line, bg: None })), sp.range.clone());
            }
            if sp.strike {
                b.push(StyleProperty::Strikethrough(true), sp.range.clone());
            }
            if sp.mono {
                b.push(StyleProperty::FontFamily(FontFamily::from(MONO_FONT)), sp.range.clone());
            }
            if sp.color.is_some() || sp.bg.is_some() {
                b.push(StyleProperty::Brush(Ink { fg: sp.color, bg: sp.bg }), sp.range.clone());
            }
        }
        let mut l = b.build(s.text);
        l.set_alignment(if s.center { Alignment::Center } else { Alignment::Start }, AlignmentOptions::default());
        l.break_all_lines(Some(s.max_width));
        l
    }
}

/// 量字缓存的条数上限。满了整张清掉重来（聊天里的词不封顶，不清会一直涨），只多量几个词。
const WIDTH_CACHE_CAP: usize = 8192;

/// 一段字排出来的样子：高（空段落也占一行，和 Field::height 同一个算法）和每行的（上沿、下沿、字宽），排版单位。
/// marks：带另色下划线（`Span::line`，自动链接）的每段字占的框（第几个这样的段，框），折到两行就是两个框；点了跳转按它。
#[derive(Clone, Debug, PartialEq)]
pub struct Lines {
    pub height: f32,
    pub rows: Arc<[[f32; 3]]>,
    pub marks: Arc<[(usize, [f32; 4])]>,
}

/// 量字：和画字同一个排版函数、同一批字体，所以量出来的和画出来的一致。界面控件自己断行（kb-ui 的 flow）时量宽，
/// 编辑页的正文按真排的行定高、画划线（`lines`）。
#[derive(Default)]
pub struct Measurer {
    set: Typesetter,
    /// 单调递增访问序号：缓存满时淘汰最久未用的一半（LRU），避免误删当前帧正在用的字宽与折行。
    tick: u64,
    /// 键是（文字、字体、字号、字重、字距）预先哈希成的 u64，查表不用为键拷字符串。64 位撞上的概率可以忽略。
    widths: HashMap<u64, (f32, u64)>,
    /// 整段排法的缓存，键是整份 Style 的哈希（编辑页每帧量好几遍同样的块）。
    lines: HashMap<u64, (Lines, u64)>,
}

fn evict_lru<V>(map: &mut HashMap<u64, (V, u64)>) {
    let mut stamps: Vec<u64> = map.values().map(|(_, s)| *s).collect();
    if stamps.is_empty() {
        return;
    }
    let mid = stamps.len() / 2;
    let (_, &mut cutoff, _) = stamps.select_nth_unstable(mid);
    map.retain(|_, (_, s)| *s >= cutoff);
}

/// 量字的唯一接口（宽度和折行）：kb-ui 的控件、kb-app 的各页、编辑页都按它量，实现只有 `Measurer`，量的和画的是同一套排版。
pub trait Measure {
    /// 一行不断行时的宽度，排版单位（逻辑像素，未乘 dpr），含末尾空格和字距（tracking，em）。
    fn width(&mut self, text: &str, font: &str, size: f32, weight: f32, tracking: f32) -> f32;
    /// 一段字按 s 折行后的高和每行。
    fn lines(&mut self, s: &Style) -> Lines;
}

impl Measure for Measurer {
    /// 一行不断行时的宽度（排版单位，含末尾空格和字距）。
    fn width(&mut self, text: &str, font: &str, size: f32, weight: f32, tracking: f32) -> f32 {
        let mut h = DefaultHasher::new();
        (text, font, [size, weight, tracking].map(f32::to_bits)).hash(&mut h);
        let key = h.finish();
        self.tick = self.tick.wrapping_add(1);
        let stamp = self.tick;
        if let Some((w, s)) = self.widths.get_mut(&key) {
            *s = stamp;
            return *w;
        }
        if self.widths.len() >= WIDTH_CACHE_CAP {
            evict_lru(&mut self.widths);
        }
        let s = Style { text, font, size, weight, line_height: 1.0, tracking, max_width: f32::INFINITY, center: false, spans: &[] };
        let w = self.set.layout(&s).full_width();
        self.widths.insert(key, (w, stamp));
        w
    }

    /// 一段字按 s 折行后的高和每行。
    fn lines(&mut self, s: &Style) -> Lines {
        let mut h = DefaultHasher::new();
        (s.text, s.font, [s.size, s.weight, s.line_height, s.tracking, s.max_width].map(f32::to_bits), s.center, s.spans).hash(&mut h);
        let key = h.finish();
        self.tick = self.tick.wrapping_add(1);
        let stamp = self.tick;
        if let Some((l, st)) = self.lines.get_mut(&key) {
            *st = stamp;
            return l.clone();
        }
        if self.lines.len() >= WIDTH_CACHE_CAP {
            evict_lru(&mut self.lines);
        }
        let layout = self.set.layout(s);
        let rows = layout.lines().map(|l| l.metrics()).map(|m| [m.block_min_coord, m.block_max_coord, m.advance - m.hanging_advance]).collect();
        let at = |i| parley::Cursor::from_byte_index(&layout, i, parley::Affinity::Downstream);
        let marks = s
            .spans
            .iter()
            .filter(|sp| sp.line.is_some())
            .enumerate()
            .flat_map(|(k, sp)| parley::Selection::new(at(sp.range.start), at(sp.range.end)).geometry(&layout).into_iter().map(move |(b, _)| (k, [b.x0 as f32, b.y0 as f32, b.x1 as f32, b.y1 as f32])))
            .collect();
        let l = Lines { height: layout.height().max(s.size * s.line_height), rows, marks };
        self.lines.insert(key, (l.clone(), stamp));
        l
    }
}

impl Measurer {
    /// 里面那个排版器：编辑页的光标、选区（Field）和量字用同一个，不再另建一份字体库。
    pub fn typesetter(&mut self) -> &mut Typesetter {
        &mut self.set
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// 没有断点的一长串字比一行宽：折成几行，每行都不超出折行宽。
    #[test]
    fn long_word_breaks_anywhere() {
        let mut ts = Typesetter::default();
        let text = "1232141244444444444444444444444444444444444444444444444444444444";
        let s = Style { text, font: "PB Serif", size: 16.0, weight: 400.0, line_height: 1.5, tracking: 0.0, max_width: 120.0, center: false, spans: &[] };
        let l = ts.layout(&s);
        assert!(l.len() > 2);
        assert!(l.lines().all(|ln| ln.metrics().advance <= 120.0 + 0.5));
    }

    /// PB Kai 只有 400/500 两档：行内加粗必须触发合成加粗，让 `**粗体**` 明显粗于正文。
    #[test]
    fn bold_span_emboldens_pb_kai() {
        use parley::PositionedLayoutItem;
        let mut ts = Typesetter::default();
        let sp = [Span { range: 0.."粗体".len(), bold: true, italic: false, underline: false, strike: false, mono: false, color: None, bg: None, line: None }];
        let s = Style { text: "粗体", font: "PB Kai", size: 17.0, weight: 400.0, line_height: 1.9, tracking: 0.0, max_width: 300.0, center: false, spans: &sp };
        let l = ts.layout(&s);
        let emboldened = l.lines().flat_map(|ln| ln.items()).any(|it| match it {
            PositionedLayoutItem::GlyphRun(r) => r.run().synthesis().embolden(),
            _ => false,
        });
        assert!(emboldened, "PB Kai 加粗段应触发合成加粗");
    }
}
