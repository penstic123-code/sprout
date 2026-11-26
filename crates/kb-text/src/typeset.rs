//! 一段字怎么排：字体、字号、字重、行高、折行宽、对齐，加上几段行内样式（加粗、斜体、下划线）。
//! 画字（kb-render）、量字（Measurer）、编辑页的命中和光标（field.rs）都调这里的 `layout`，排版只有一份。

use std::{
    collections::HashMap,
    hash::{DefaultHasher, Hash, Hasher},
    ops::Range,
};

use parley::{Alignment, AlignmentOptions, FontContext, FontFamily, FontStyle, FontWeight, Layout, LayoutContext, LineHeight, StyleProperty};

/// 一段行内样式：原文里的字节范围和三种装饰。
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct Span {
    pub range: Range<usize>,
    pub bold: bool,
    pub italic: bool,
    pub underline: bool,
}

/// 排一段字要的全部参数（排版单位；画的时候整体再乘缩放）。
#[derive(Clone, Copy, Debug)]
pub struct Style<'a> {
    pub text: &'a str,
    pub font: &'a str,
    pub size: f32,
    pub weight: f32,
    pub line_height: f32,
    pub max_width: f32,
    pub center: bool,
    pub spans: &'a [Span],
}

/// 字体库 + parley 的排版上下文。字体库注册一次很贵，所以画字、量字、编辑各持有一个、反复用。
pub struct Typesetter {
    fonts: FontContext,
    layouts: LayoutContext<()>,
}

impl Typesetter {
    /// extra：用户加的字体文件（fonts::context）；画字、量字、编辑必须拿同一份，排出来才一致。
    pub fn new(extra: &[Vec<u8>]) -> Self {
        Self { fonts: crate::fonts::context(extra), layouts: LayoutContext::new() }
    }

    pub fn layout(&mut self, s: &Style) -> Layout<()> {
        let mut b = self.layouts.ranged_builder(&mut self.fonts, s.text, 1.0, true);
        b.push_default(StyleProperty::FontFamily(FontFamily::from(s.font)));
        b.push_default(StyleProperty::FontSize(s.size));
        b.push_default(StyleProperty::FontWeight(FontWeight::new(s.weight)));
        b.push_default(StyleProperty::LineHeight(LineHeight::FontSizeRelative(s.line_height)));
        for sp in s.spans {
            if sp.bold {
                b.push(StyleProperty::FontWeight(FontWeight::BOLD), sp.range.clone());
            }
            if sp.italic {
                b.push(StyleProperty::FontStyle(FontStyle::Italic), sp.range.clone());
            }
            if sp.underline {
                b.push(StyleProperty::Underline(true), sp.range.clone());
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

/// 量字宽：和画字同一个排版函数，所以量出来的宽度和画出来的一致。界面控件自己断行（kb-ui 的 flow）时用。
pub struct Measurer {
    set: Typesetter,
    /// 键是（文字、字体、字号、字重）预先哈希成的 u64，查表不用为键拷字符串。64 位撞上的概率可以忽略。
    widths: HashMap<u64, f32>,
}

impl Measurer {
    pub fn new(extra: &[Vec<u8>]) -> Self {
        Self { set: Typesetter::new(extra), widths: HashMap::new() }
    }

    /// 一行不断行时的宽度（排版单位，含末尾空格）。
    pub fn width(&mut self, text: &str, font: &str, size: f32, weight: f32) -> f32 {
        let mut h = DefaultHasher::new();
        (text, font, size.to_bits(), weight.to_bits()).hash(&mut h);
        let key = h.finish();
        if let Some(w) = self.widths.get(&key) {
            return *w;
        }
        if self.widths.len() >= WIDTH_CACHE_CAP {
            self.widths.clear();
        }
        let s = Style { text, font, size, weight, line_height: 1.0, max_width: f32::INFINITY, center: false, spans: &[] };
        let w = self.set.layout(&s).full_width();
        self.widths.insert(key, w);
        w
    }
}
