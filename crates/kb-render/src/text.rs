//! 文字：parley 排版，排好的字形交给 vello。排版结果按（文字、字体、字号……）缓存，
//! 白板缩放时只换 transform，不重排；一帧没用到的排版结果丢掉。

use std::{
    collections::HashMap,
    hash::{DefaultHasher, Hash, Hasher},
};

use kb_scene::draw::{Align, Text};
use parley::{
    Alignment, AlignmentOptions, FontContext, FontFamily, FontWeight, Layout, LayoutContext, LineHeight,
    PositionedLayoutItem, StyleProperty,
};
use vello::{
    FontEmbolden, Glyph, Scene,
    kurbo::{Affine, Diagonal2, Join},
    peniko::{Color, Fill},
};

/// 缓存键：（文字、字体、数字、对齐）预先哈希成一个 u64，查表不用为键拷字符串。64 位撞上的概率可以忽略。
fn digest(text: &str, font: &str, nums: &[u32], center: bool) -> u64 {
    let mut h = DefaultHasher::new();
    (text, font, nums, center).hash(&mut h);
    h.finish()
}

pub struct TextCache {
    fonts: FontContext,
    layouts: LayoutContext<()>,
    cache: HashMap<u64, (Layout<()>, bool)>,
}

impl TextCache {
    /// extra：用户加的字体文件（见 fonts::context）；必须和 Measurer 拿同一份。
    pub fn new(extra: &[Vec<u8>]) -> Self {
        Self { fonts: crate::fonts::context(extra), layouts: LayoutContext::new(), cache: HashMap::new() }
    }

    /// base 是外面一组图元的变换（歪着贴的卡），字形跟着整组转。
    pub fn draw(&mut self, scene: &mut Scene, t: &Text, base: Affine) {
        let key = digest(&t.text, &t.font, &[t.size, t.weight, t.line_height, t.max_width].map(f32::to_bits), t.align == Align::Center);
        let (fonts, layouts) = (&mut self.fonts, &mut self.layouts);
        let entry = self.cache.entry(key).or_insert_with(|| (layout(fonts, layouts, t), true));
        entry.1 = true;
        let transform = base * Affine::translate((t.origin[0] as f64, t.origin[1] as f64)) * Affine::scale(t.scale as f64);
        let color = Color::new(t.color);
        for line in entry.0.lines().take(t.max_lines as usize) {
            for item in line.items() {
                let PositionedLayoutItem::GlyphRun(run) = item else { continue };
                let r = run.run();
                // parley 的 NormalizedCoord 是 i16 的包装，vello 要裸 i16（plan.md 第 1 节）。可变字体才有，平时为空。
                let coords: Vec<i16> = r.normalized_coords().iter().map(|c| c.to_bits()).collect();
                let glyphs = || run.positioned_glyphs().map(|g| Glyph { id: g.id, x: g.x, y: g.y });
                // 手写加粗：字形轮廓往外扩半个 stroke（圆角接头），和"填充后同色描一圈 stroke 宽"是同一个外形。
                // 扩好的轮廓由 vello 按（字形、字号、扩多少）缓存，每帧只画一遍填充；描一圈要每帧在 GPU 上展开描边、字形多画一遍，
                // 远看一屏几千个小字时是缩到全景那一段的大头。宽是排版单位，transform 里已乘 scale，所以跟着白板缩放；排版宽度不变。
                let grow = f64::from(t.stroke) / 2.0;
                let bold = FontEmbolden::new(Diagonal2::new(grow, grow)).with_join(Join::Round);
                scene.draw_glyphs(r.font()).font_size(r.font_size()).font_embolden(bold).transform(transform).normalized_coords(&coords).brush(color).draw(Fill::NonZero, glyphs());
            }
        }
    }

    /// 一帧结束：丢掉这帧没用到的排版。
    pub fn sweep(&mut self) {
        self.cache.retain(|_, (_, used)| std::mem::take(used));
    }
}

/// 量字宽：和画字同一个排版函数，所以量出来的宽度和画出来的一致。界面控件自己断行（kb-ui 的 flow）时用。
/// 结果按（文字、字体、字号、字重）缓存；满了整张清掉重来（聊天里的词不封顶，不清会一直涨）。
/// 量字缓存的条数上限。清掉重来只多量几个词。
const WIDTH_CACHE_CAP: usize = 8192;

pub struct Measurer {
    fonts: FontContext,
    layouts: LayoutContext<()>,
    widths: HashMap<u64, f32>,
}

impl Measurer {
    pub fn new(extra: &[Vec<u8>]) -> Self {
        Self { fonts: crate::fonts::context(extra), layouts: LayoutContext::new(), widths: HashMap::new() }
    }

    /// 一行不断行时的宽度（排版单位，含末尾空格）。
    pub fn width(&mut self, text: &str, font: &str, size: f32, weight: f32) -> f32 {
        let key = digest(text, font, &[size.to_bits(), weight.to_bits()], false);
        if let Some(w) = self.widths.get(&key) {
            return *w;
        }
        if self.widths.len() >= WIDTH_CACHE_CAP {
            self.widths.clear();
        }
        let t = Text {
            text: text.to_string(),
            font: font.to_string(),
            origin: [0.0, 0.0],
            size,
            weight,
            line_height: 1.0,
            max_width: f32::INFINITY,
            max_lines: 1,
            align: Align::Start,
            color: [0.0; 4],
            scale: 1.0,
            stroke: 0.0,
        };
        let w = layout(&mut self.fonts, &mut self.layouts, &t).full_width();
        self.widths.insert(key, w);
        w
    }
}

fn layout(fonts: &mut FontContext, layouts: &mut LayoutContext<()>, t: &Text) -> Layout<()> {
    let mut b = layouts.ranged_builder(fonts, &t.text, 1.0, true);
    b.push_default(StyleProperty::FontFamily(FontFamily::from(t.font.as_str())));
    b.push_default(StyleProperty::FontSize(t.size));
    b.push_default(StyleProperty::FontWeight(FontWeight::new(t.weight)));
    b.push_default(StyleProperty::LineHeight(LineHeight::FontSizeRelative(t.line_height)));
    let mut l = b.build(&t.text);
    let align = if t.align == Align::Center { Alignment::Center } else { Alignment::Start };
    l.set_alignment(align, AlignmentOptions::default());
    l.break_all_lines(Some(t.max_width));
    l
}
