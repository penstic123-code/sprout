//! 原生矢量 EPUB 分页与排版：将 `EpubBook` 的章节与语义块排到虚拟纸页（左下原点点坐标，与 PDF 页坐标体系一致），
//! 同时产出每页逐字 `TextLayer`、目录 `OutlineItem`、绘制指令（文字行 / 引文竖条 / 代码底框）与 CFI 双向定位。

use std::{
    cell::RefCell,
    collections::HashMap,
    hash::{DefaultHasher, Hash, Hasher},
    ops::Range,
};

use kb_reader::{Char, EpubBlock, EpubBook, OutlineItem, SearchHit, TextLayer};
use kb_scene::measure;
use kb_text::Measure as _;
use kb_theme::Theme;

thread_local! {
    /// 复用 parley 字体库：测量整行实际宽度与单字前进量，确保 EPUB 矢量字与 `TextLayer` 选区框像素对齐。
    static MEASURER: RefCell<kb_text::Measurer> = RefCell::default();
}

/// 排版后的块样式分类（渲染时从 `theme.ui.page_text` 取对应字体与字色）。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LineStyle {
    Heading(u8),
    Body,
    Quote,
    Code,
    ListItem,
}

/// 虚拟页上的一行矢量文本（页面左下原点，点坐标）。
#[derive(Clone, Debug)]
pub struct EpubLine {
    pub x: f32,
    pub top_y: f32,
    pub max_w: f32,
    pub size: f32,
    pub line_height: f32,
    pub style: LineStyle,
    pub text: String,
}

/// 虚拟页上的矢量绘制指令（底框 / 竖条在先，文字行在后）。
#[derive(Clone, Debug)]
pub enum EpubDraw {
    QuoteBar([f32; 4]),
    CodeBox([f32; 4]),
    Line(EpubLine),
}

/// 一页里某个 EPUB 块覆盖的 `TextLayer` 字符下标区间。
#[derive(Clone, Debug)]
pub struct BlockSpan {
    pub cfi: String,
    pub range: Range<usize>,
}

/// 单页分页结果。
#[derive(Clone, Debug, Default)]
pub struct EpubPage {
    pub draws: Vec<EpubDraw>,
    pub blocks: Vec<BlockSpan>,
}

/// 整本 EPUB 的矢量分页产物。
pub struct EpubLayout {
    pub sizes: Vec<[f32; 2]>,
    pub outline: Vec<OutlineItem>,
    pub layers: HashMap<u32, TextLayer>,
    pub pages: Vec<EpubPage>,
}

/// EPUB 字号步进范围（`-3..=5`，对应 `0.7..=1.5` 倍）。
pub const FONT_MIN: i8 = -3;
pub const FONT_MAX: i8 = 5;

/// 计算 EPUB 步进档位对应的字号倍数（整数运算避免引入浮点字面量）。
pub fn font_scale(step: i8) -> f32 {
    let clamped = step.clamp(FONT_MIN, FONT_MAX);
    (10 + i32::from(clamped)) as f32 / (10_i32 as f32)
}

/// 计算影响 EPUB 排版的主题摘要键（纸面字号、步进档、背景色、字体、EPUB 版面数变化时自动重排）。
pub fn theme_key(theme: &Theme, step: i8) -> u64 {
    let paper = theme.ui_style("page_paper", &[]);
    let r = &theme.ui.read;
    let pt = &theme.ui.page_text;
    let mut h = DefaultHasher::new();
    step.clamp(FONT_MIN, FONT_MAX).hash(&mut h);
    paper.body.size.to_bits().hash(&mut h);
    paper.fill.0.map(f32::to_bits).hash(&mut h);
    theme.global.background.0.map(f32::to_bits).hash(&mut h);
    (pt.body.size.to_bits(), pt.heading.size.to_bits(), pt.quote.size.to_bits(), pt.code.size.to_bits()).hash(&mut h);
    kb_ui::font_of(&pt.body, &theme.global.font).hash(&mut h);
    kb_ui::font_of(&pt.heading, &theme.global.font).hash(&mut h);
    kb_ui::font_of(&pt.quote, &theme.global.font).hash(&mut h);
    kb_ui::font_of(&pt.code, &theme.global.font_mono).hash(&mut h);
    r.epub_page.map(f32::to_bits).hash(&mut h);
    r.epub_inset.map(f32::to_bits).hash(&mut h);
    r.epub_scale.map(f32::to_bits).hash(&mut h);
    r.epub_line.map(f32::to_bits).hash(&mut h);
    r.epub_step.map(f32::to_bits).hash(&mut h);
    theme.version.hash(&mut h);
    h.finish()
}

struct StyleSpec<'a> {
    font: &'a str,
    size: f32,
    weight: f32,
    tracking: f32,
    line_height: f32,
    line_style: LineStyle,
}

impl StyleSpec<'_> {
    fn row_h(&self) -> f32 {
        self.size * self.line_height
    }
}

struct Builder<'a> {
    theme: &'a Theme,
    page_w: f32,
    page_h: f32,
    inset_x: f32,
    inset_y: f32,
    content_w: f32,
    pages: Vec<EpubPage>,
    layers: HashMap<u32, TextLayer>,
    cur_page: EpubPage,
    cur_chars: Vec<Char>,
    y_top: f32,
    char_widths: HashMap<(char, &'a str, u32, u32, u32), f32>,
}

impl<'a> Builder<'a> {
    fn new(theme: &'a Theme) -> Self {
        let r = &theme.ui.read;
        let [page_w, page_h] = [r.epub_page[0].max(1.0), r.epub_page[1].max(1.0)];
        let [inset_x, inset_y] = r.epub_inset;
        let content_w = (page_w - 2.0 * inset_x).max(1.0);
        Self {
            theme,
            page_w,
            page_h,
            inset_x,
            inset_y,
            content_w,
            pages: Vec::new(),
            layers: HashMap::new(),
            cur_page: EpubPage::default(),
            cur_chars: Vec::new(),
            y_top: page_h - inset_y,
            char_widths: HashMap::new(),
        }
    }

    fn has_content(&self) -> bool {
        !self.cur_page.draws.is_empty() || !self.cur_chars.is_empty()
    }

    fn flush_page(&mut self) {
        let page_idx = self.pages.len() as u32;
        let chars = std::mem::take(&mut self.cur_chars);
        let page = std::mem::take(&mut self.cur_page);
        self.layers.insert(page_idx, TextLayer { chars });
        self.pages.push(page);
        self.y_top = self.page_h - self.inset_y;
    }

    fn char_width(&mut self, ch: char, font: &'a str, size: f32, weight: f32, tracking: f32) -> f32 {
        let key = (ch, font, size.to_bits(), weight.to_bits(), tracking.to_bits());
        if let Some(&w) = self.char_widths.get(&key) {
            return w;
        }
        let mut buf = [0u8; 4];
        let s = ch.encode_utf8(&mut buf);
        let w = MEASURER.with_borrow_mut(|m| m.width(s, font, size, weight, tracking));
        self.char_widths.insert(key, w);
        w
    }

    fn line_width(&self, text: &str, font: &str, size: f32, weight: f32, tracking: f32) -> f32 {
        if text.is_empty() {
            return 0.0;
        }
        MEASURER.with_borrow_mut(|m| m.width(text, font, size, weight, tracking))
    }

    /// 用 `kb_scene::measure::wrap` 折行后再按真实字形宽度兜底细分，防止全角引号/破折号等撑出页边。
    fn wrap_prose(&self, text: &str, spec: &StyleSpec<'a>, max_w: f32) -> Vec<String> {
        let trimmed = text.trim();
        if trimmed.is_empty() {
            return Vec::new();
        }
        let mut out = Vec::new();
        for para in trimmed.split('\n') {
            let p = para.trim();
            if p.is_empty() {
                continue;
            }
            for seg in measure::wrap(p, spec.size, spec.tracking, max_w, usize::MAX).iter() {
                self.fit_segment(seg, spec, max_w, &mut out);
            }
        }
        out
    }

    /// 代码块按显式换行保留缩进，超宽时再折断。
    fn wrap_code(&self, text: &str, spec: &StyleSpec<'a>, max_w: f32) -> Vec<String> {
        let mut out = Vec::new();
        for raw in text.trim_matches('\n').split('\n') {
            if raw.is_empty() {
                out.push(String::new());
            } else {
                self.fit_segment(raw, spec, max_w, &mut out);
            }
        }
        out
    }

    fn fit_segment(&self, seg: &str, spec: &StyleSpec<'a>, max_w: f32, out: &mut Vec<String>) {
        if seg.is_empty() || self.line_width(seg, spec.font, spec.size, spec.weight, spec.tracking) <= max_w {
            out.push(seg.to_string());
            return;
        }
        let mut rest = seg;
        while !rest.is_empty() {
            if self.line_width(rest, spec.font, spec.size, spec.weight, spec.tracking) <= max_w {
                out.push(rest.to_string());
                break;
            }
            let mut cut = 0;
            let mut last_space = None;
            for (idx, ch) in rest.char_indices() {
                let next = idx + ch.len_utf8();
                let w = self.line_width(&rest[..next], spec.font, spec.size, spec.weight, spec.tracking);
                if w > max_w && idx > 0 {
                    break;
                }
                cut = next;
                if ch.is_whitespace() {
                    last_space = Some(next);
                }
            }
            if cut == 0 {
                cut = rest.chars().next().map_or(rest.len(), char::len_utf8);
            }
            let split_at = last_space.filter(|&sp| sp > 0 && sp < cut && !rest[..sp].trim().is_empty()).unwrap_or(cut);
            out.push(rest[..split_at].to_string());
            rest = &rest[split_at..];
        }
    }

    fn push_line(&mut self, text: &str, x: f32, max_w: f32, spec: &StyleSpec<'a>) {
        let lh = spec.row_h();
        let line_top = self.y_top;
        self.cur_page.draws.push(EpubDraw::Line(EpubLine {
            x,
            top_y: line_top,
            max_w,
            size: spec.size,
            line_height: spec.line_height,
            style: spec.line_style,
            text: text.to_string(),
        }));
        if !text.is_empty() {
            let full_w = self.line_width(text, spec.font, spec.size, spec.weight, spec.tracking);
            let mut widths = Vec::with_capacity(text.chars().count());
            let mut sum_w = 0.0;
            for ch in text.chars() {
                let cw = self.char_width(ch, spec.font, spec.size, spec.weight, spec.tracking);
                widths.push((ch, cw));
                sum_w += cw;
            }
            let scale = if sum_w > 0.0 && full_w > 0.0 { full_w / sum_w } else { 1.0 };
            let char_bottom = line_top - (lh + spec.size) / 2.0;
            let mut cx = x;
            for (ch, cw) in widths {
                let w = cw * scale;
                self.cur_chars.push(Char { ch, rect: [cx, char_bottom, w, spec.size] });
                cx += w;
            }
        }
        self.y_top -= lh;
    }

    fn push_newline(&mut self) {
        self.cur_chars.push(Char { ch: '\n', rect: [0.0; 4] });
    }

    fn push_space(&mut self) {
        self.cur_chars.push(Char { ch: ' ', rect: [0.0; 4] });
    }

    fn place_block(&mut self, block: &EpubBlock, base_fs: f32) {
        let r = &self.theme.ui.read;
        let pt = &self.theme.ui.page_text;
        let fallback_font = &self.theme.global.font;
        let fallback_mono = &self.theme.global.font_mono;

        match block {
            EpubBlock::Heading { level, text, cfi } => {
                let size = if *level <= 1 { base_fs * r.epub_scale[1] } else { base_fs * r.epub_scale[2] };
                let spec = StyleSpec {
                    font: kb_ui::font_of(&pt.heading, fallback_font),
                    size,
                    weight: pt.heading.weight,
                    tracking: pt.heading.tracking,
                    line_height: r.epub_line[1],
                    line_style: LineStyle::Heading(*level),
                };
                let lines = self.wrap_prose(text, &spec, self.content_w);
                if lines.is_empty() {
                    return;
                }
                let before = if self.has_content() { r.epub_step[1] } else { 0.0 };
                let block_h = lines.len() as f32 * spec.row_h() + r.epub_step[2];
                // 标题防孤行：若当前页剩余高度不够放标题加至少一行后续正文，推到下一页页顶。
                if self.has_content() && self.y_top - before - block_h - r.epub_min_room < self.inset_y {
                    self.flush_page();
                } else {
                    self.y_top -= before;
                }
                self.emit_lines(&lines, cfi, self.inset_x, self.content_w, &spec, false, None);
                self.y_top -= r.epub_step[2];
            }
            EpubBlock::Paragraph { text, cfi } => {
                let spec = StyleSpec {
                    font: kb_ui::font_of(&pt.body, fallback_font),
                    size: base_fs,
                    weight: pt.body.weight,
                    tracking: pt.body.tracking,
                    line_height: r.epub_line[0],
                    line_style: LineStyle::Body,
                };
                let lines = self.wrap_prose(text, &spec, self.content_w);
                if lines.is_empty() {
                    return;
                }
                self.emit_lines(&lines, cfi, self.inset_x, self.content_w, &spec, false, None);
                self.y_top -= r.epub_step[0];
            }
            EpubBlock::Quote { text, cfi } => {
                let spec = StyleSpec {
                    font: kb_ui::font_of(&pt.quote, fallback_font),
                    size: base_fs,
                    weight: pt.quote.weight,
                    tracking: pt.quote.tracking,
                    line_height: r.epub_line[2],
                    line_style: LineStyle::Quote,
                };
                let indent = r.epub_step[3];
                let x = self.inset_x + indent;
                let max_w = (self.content_w - indent).max(1.0);
                let lines = self.wrap_prose(text, &spec, max_w);
                if lines.is_empty() {
                    return;
                }
                self.emit_lines(&lines, cfi, x, max_w, &spec, false, Some((false, 0.0)));
                self.y_top -= r.epub_step[0];
            }
            EpubBlock::Code { text, cfi } => {
                let spec = StyleSpec {
                    font: kb_ui::font_of(&pt.code, fallback_mono),
                    size: base_fs * r.epub_scale[3],
                    weight: pt.code.weight,
                    tracking: pt.code.tracking,
                    line_height: r.epub_line[3],
                    line_style: LineStyle::Code,
                };
                let box_pad = r.epub_step[4];
                let x = self.inset_x + box_pad;
                let max_w = (self.content_w - 2.0 * box_pad).max(1.0);
                let lines = self.wrap_code(text, &spec, max_w);
                if lines.is_empty() {
                    return;
                }
                self.emit_lines(&lines, cfi, x, max_w, &spec, true, Some((true, box_pad)));
                self.y_top -= r.epub_step[0];
            }
            EpubBlock::ListItem { text, cfi } => {
                let spec = StyleSpec {
                    font: kb_ui::font_of(&pt.body, fallback_font),
                    size: base_fs,
                    weight: pt.body.weight,
                    tracking: pt.body.tracking,
                    line_height: r.epub_line[0],
                    line_style: LineStyle::ListItem,
                };
                let indent = r.epub_list_indent;
                let x = self.inset_x + indent;
                let max_w = (self.content_w - indent).max(1.0);
                let lines = self.wrap_prose(text, &spec, max_w);
                if lines.is_empty() {
                    return;
                }
                self.emit_list_lines(&lines, cfi, x, max_w, &spec);
                self.y_top -= r.epub_step[0];
            }
        }
    }

    fn close_group(&mut self, is_code: bool, box_pad: f32, group_top: f32, group_bottom: f32, insert_at: usize) {
        let r = &self.theme.ui.read;
        let rect = if is_code {
            [self.inset_x, group_bottom - box_pad, self.content_w, group_top - group_bottom + box_pad]
        } else {
            [self.inset_x, group_bottom, r.epub_bar[0], group_top - group_bottom]
        };
        let draw = if is_code { EpubDraw::CodeBox(rect) } else { EpubDraw::QuoteBar(rect) };
        let idx = insert_at.min(self.cur_page.draws.len());
        self.cur_page.draws.insert(idx, draw);
    }

    #[allow(clippy::too_many_arguments)]
    fn emit_lines(
        &mut self,
        lines: &[String],
        cfi: &str,
        x: f32,
        max_w: f32,
        spec: &StyleSpec<'a>,
        explicit_breaks: bool,
        group: Option<(bool, f32)>,
    ) {
        let lh = spec.row_h();
        let pad = group.map_or(0.0, |(_, p)| p);
        if self.has_content() && self.y_top - pad * 2.0 - lh < self.inset_y {
            self.flush_page();
        }
        if pad > 0.0 {
            self.y_top -= pad;
        }
        let mut cfi_start = self.cur_chars.len();
        let mut insert_at = self.cur_page.draws.len();
        let mut group_top: Option<f32> = None;
        let mut group_bottom = self.y_top;

        for (li, line) in lines.iter().enumerate() {
            if self.y_top - lh - pad < self.inset_y && self.has_content() {
                if let (Some((is_code, bp)), Some(gt)) = (group, group_top.take()) {
                    self.close_group(is_code, bp, gt, group_bottom, insert_at);
                }
                let end = self.cur_chars.len();
                if end > cfi_start {
                    self.cur_page.blocks.push(BlockSpan { cfi: cfi.to_string(), range: cfi_start..end });
                }
                self.flush_page();
                if pad > 0.0 {
                    self.y_top -= pad;
                }
                cfi_start = self.cur_chars.len();
                insert_at = self.cur_page.draws.len();
            }
            group_top.get_or_insert(self.y_top + pad);
            self.push_line(line, x, max_w, spec);
            group_bottom = self.y_top;
            if li + 1 < lines.len() {
                if explicit_breaks {
                    self.push_newline();
                } else if line.chars().last().is_some_and(is_ascii_word)
                    && lines[li + 1].chars().next().is_some_and(is_ascii_word)
                {
                    self.push_space();
                }
            }
        }
        self.push_newline();
        if let (Some((is_code, bp)), Some(gt)) = (group, group_top) {
            self.close_group(is_code, bp, gt, group_bottom, insert_at);
        }
        if pad > 0.0 {
            self.y_top -= pad;
        }
        let end = self.cur_chars.len();
        if end > cfi_start {
            self.cur_page.blocks.push(BlockSpan { cfi: cfi.to_string(), range: cfi_start..end });
        }
    }

    fn emit_list_lines(&mut self, lines: &[String], cfi: &str, x: f32, max_w: f32, spec: &StyleSpec<'a>) {
        let lh = spec.row_h();
        if self.has_content() && self.y_top - lh < self.inset_y {
            self.flush_page();
        }
        let mut cfi_start = self.cur_chars.len();
        for (li, line) in lines.iter().enumerate() {
            if self.y_top - lh < self.inset_y && self.has_content() {
                let end = self.cur_chars.len();
                if end > cfi_start {
                    self.cur_page.blocks.push(BlockSpan { cfi: cfi.to_string(), range: cfi_start..end });
                }
                self.flush_page();
                cfi_start = self.cur_chars.len();
            }
            if li == 0 {
                // 项目符号与第一行同高，但不写入 TextLayer。
                let bullet_top = self.y_top;
                self.cur_page.draws.push(EpubDraw::Line(EpubLine {
                    x: self.inset_x,
                    top_y: bullet_top,
                    max_w: self.theme.ui.read.epub_list_indent,
                    size: spec.size,
                    line_height: spec.line_height,
                    style: LineStyle::ListItem,
                    text: "•".into(),
                }));
            }
            self.push_line(line, x, max_w, spec);
            if li + 1 < lines.len()
                && line.chars().last().is_some_and(is_ascii_word)
                && lines[li + 1].chars().next().is_some_and(is_ascii_word)
            {
                self.push_space();
            }
        }
        self.push_newline();
        let end = self.cur_chars.len();
        if end > cfi_start {
            self.cur_page.blocks.push(BlockSpan { cfi: cfi.to_string(), range: cfi_start..end });
        }
    }
}

fn is_ascii_word(c: char) -> bool {
    c.is_ascii_alphanumeric() || matches!(c, ',' | '.' | ';' | ':' | ')' | ']' | '"')
}

/// 将 `EpubBook` 按当前主题的纸面字号、缩放倍数与 `[ui.read]` 版面参数排成纯矢量虚拟页。
pub fn paginate(epub: &EpubBook, theme: &Theme, scale: f32) -> EpubLayout {
    let r = &theme.ui.read;
    let paper = theme.ui_style("page_paper", &[]);
    let ui_body = if paper.body.size > 0.0 { paper.body.size } else { theme.ui.page_text.body.size };
    let base_fs = (ui_body * r.epub_scale[0] * scale.max(0.5)).max(1.0);

    let mut b = Builder::new(theme);
    let mut chapter_pages = Vec::with_capacity(epub.chapters.len());
    for (ci, ch) in epub.chapters.iter().enumerate() {
        if ci > 0 && b.has_content() {
            b.flush_page();
        }
        chapter_pages.push(b.pages.len() as u32);
        for block in &ch.blocks {
            b.place_block(block, base_fs);
        }
    }
    if b.has_content() || (b.pages.is_empty() && !epub.chapters.is_empty()) {
        b.flush_page();
    }

    let sizes = vec![[b.page_w, b.page_h]; b.pages.len()];
    let last_page = sizes.len().saturating_sub(1) as u32;
    let outline = epub
        .toc
        .iter()
        .map(|t| OutlineItem {
            title: t.title.clone(),
            page: chapter_pages.get(t.chapter).copied().unwrap_or(0).min(last_page),
            depth: u8::try_from(t.level.saturating_sub(1)).unwrap_or(u8::MAX),
        })
        .collect();

    EpubLayout { sizes, outline, layers: b.layers, pages: b.pages }
}

fn rects_overlap(a: [f32; 4], b: [f32; 4]) -> bool {
    a[0] < b[2] && a[2] > b[0] && a[1] < b[3] && a[3] > b[1]
}

fn compact_chars(layer: &TextLayer, range: Range<usize>, drop_ws: bool) -> Vec<(char, usize)> {
    let mut out = Vec::new();
    for i in range {
        let Some(c) = layer.chars.get(i) else { break };
        if c.ch == '\r' || c.ch == '\n' || (drop_ws && c.ch.is_whitespace()) {
            continue;
        }
        out.push((c.ch, i));
    }
    out
}

fn find_in_range(layer: &TextLayer, range: Range<usize>, query: &str) -> Option<Range<usize>> {
    for drop_ws in [false, true] {
        let q: Vec<char> = query.chars().filter(|c| *c != '\r' && *c != '\n' && (!drop_ws || !c.is_whitespace())).collect();
        if q.is_empty() {
            return None;
        }
        let hay = compact_chars(layer, range.clone(), drop_ws);
        if hay.len() < q.len() {
            continue;
        }
        if let Some(pos) = hay.windows(q.len()).position(|w| w.iter().zip(&q).all(|((hc, _), qc)| hc == qc)) {
            let start = hay[pos].1;
            let end = hay[pos + q.len() - 1].1 + 1;
            return Some(start..end);
        }
    }
    None
}

fn cfi_matches(block_cfi: &str, query_cfi: &str) -> bool {
    if block_cfi == query_cfi {
        return true;
    }
    let b_inner = block_cfi.strip_prefix("epubcfi(").and_then(|s| s.strip_suffix(')')).unwrap_or(block_cfi);
    let q_inner = query_cfi.strip_prefix("epubcfi(").and_then(|s| s.strip_suffix(')')).unwrap_or(query_cfi);
    let q_base = q_inner.split(':').next().unwrap_or(q_inner);
    q_base == b_inner || q_base.strip_prefix(b_inner).is_some_and(|rest| rest.starts_with('/'))
}

impl EpubLayout {
    /// 返回指定虚拟页首个块的 CFI（供调整 EPUB 字号时锚定当前段落）。
    pub fn page_cfi(&self, page: u32) -> Option<&str> {
        self.pages.get(page as usize).and_then(|p| p.blocks.first()).map(|b| b.cfi.as_str())
    }

    /// 查找指定块 CFI 在当前排版下所在的虚拟页码（从 0 数）。
    pub fn page_for_cfi(&self, cfi: &str) -> Option<u32> {
        self.pages.iter().enumerate().find(|(_, p)| p.blocks.iter().any(|b| cfi_matches(&b.cfi, cfi))).map(|(i, _)| i as u32)
    }

    /// 根据页码与页面矩形反查覆盖该选区的 `EpubBlock` CFI。
    pub fn cfi_at(&self, page: u32, rects: &[[f32; 4]]) -> Option<String> {
        let ep = self.pages.get(page as usize)?;
        let layer = self.layers.get(&page)?;
        if ep.blocks.is_empty() {
            return None;
        }
        if rects.is_empty() {
            return ep.blocks.first().map(|b| b.cfi.clone());
        }
        let boxes: Vec<[f32; 4]> = rects.iter().map(|r| [r[0], r[1], r[0] + r[2], r[1] + r[3]]).collect();
        ep.blocks
            .iter()
            .max_by_key(|blk| {
                layer.chars[blk.range.clone()]
                    .iter()
                    .filter(|c| {
                        c.rect[2] > 0.0
                            && c.rect[3] > 0.0
                            && boxes.iter().any(|&b| rects_overlap([c.rect[0], c.rect[1], c.rect[0] + c.rect[2], c.rect[1] + c.rect[3]], b))
                    })
                    .count()
            })
            .map(|b| b.cfi.clone())
    }

    /// 将 EPUB 摘录（`cfi` + 正文/上下文）解算为当前排版下的 `(虚拟页码, 字符矩形列表)`。
    pub fn resolve_mark(
        &self,
        cfi: Option<&str>,
        needle: Option<&str>,
        quote: Option<&str>,
        fallback_page: Option<u32>,
        fallback_rects: &[[f32; 4]],
    ) -> Option<(u32, Vec<[f32; 4]>)> {
        let matched_blocks: Vec<(u32, Range<usize>)> = match cfi {
            Some(c) => self
                .pages
                .iter()
                .enumerate()
                .flat_map(|(pi, ep)| {
                    ep.blocks
                        .iter()
                        .filter(move |b| cfi_matches(&b.cfi, c))
                        .map(move |b| (pi as u32, b.range.clone()))
                })
                .collect(),
            None => Vec::new(),
        };

        for text in [needle, quote].into_iter().flatten() {
            let trimmed = text.trim();
            if trimmed.is_empty() {
                continue;
            }
            for (p, range) in &matched_blocks {
                if let Some(layer) = self.layers.get(p)
                    && let Some(hit) = find_in_range(layer, range.clone(), trimmed)
                {
                    return Some((*p, kb_reader::rects(layer, hit)));
                }
            }
            for (p, _) in &matched_blocks {
                if let Some(layer) = self.layers.get(p)
                    && let Some(hit) = find_in_range(layer, 0..layer.chars.len(), trimmed)
                {
                    return Some((*p, kb_reader::rects(layer, hit)));
                }
            }
            for pi in 0..self.pages.len() as u32 {
                if let Some(layer) = self.layers.get(&pi)
                    && let Some(hit) = find_in_range(layer, 0..layer.chars.len(), trimmed)
                {
                    return Some((pi, kb_reader::rects(layer, hit)));
                }
            }
        }

        if let Some((p, range)) = matched_blocks.first()
            && let Some(layer) = self.layers.get(p)
        {
            return Some((*p, kb_reader::rects(layer, range.clone())));
        }

        fallback_page.and_then(|p| p.checked_sub(1)).map(|p| {
            let last = self.sizes.len().saturating_sub(1) as u32;
            (p.min(last), fallback_rects.to_vec())
        })
    }

    /// 在所有已分页的 `TextLayer` 上做大小写不敏感子串搜索。
    pub fn search(&self, query: &str) -> Vec<SearchHit> {
        let q: Vec<char> = query.trim().chars().flat_map(char::to_lowercase).collect();
        if q.is_empty() {
            return Vec::new();
        }
        let mut hits = Vec::new();
        for pi in 0..self.pages.len() as u32 {
            let Some(layer) = self.layers.get(&pi) else { continue };
            let folded: Vec<(char, usize)> = layer
                .chars
                .iter()
                .enumerate()
                .filter(|(_, c)| c.ch != '\r' && c.ch != '\n')
                .flat_map(|(idx, c)| c.ch.to_lowercase().map(move |lc| (lc, idx)))
                .collect();
            if folded.len() < q.len() {
                continue;
            }
            let mut i = 0;
            while i + q.len() <= folded.len() {
                if folded[i..i + q.len()].iter().zip(&q).all(|((fc, _), qc)| fc == qc) {
                    let start = folded[i].1;
                    let end = folded[i + q.len() - 1].1 + 1;
                    let rects = kb_reader::rects(layer, start..end);
                    let snip_start = start.saturating_sub(12);
                    let snip_end = (end + 12).min(layer.chars.len());
                    let snippet = kb_reader::quote(layer, snip_start..snip_end).replace('\n', " ").trim().to_string();
                    if !rects.is_empty() {
                        hits.push(SearchHit { page: pi, rects, snippet });
                    }
                    i += q.len();
                } else {
                    i += 1;
                }
            }
        }
        hits
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample_book() -> EpubBook {
        use std::sync::atomic::{AtomicUsize, Ordering};
        static SEQ: AtomicUsize = AtomicUsize::new(0);
        let seq = SEQ.fetch_add(1, Ordering::Relaxed);
        let dir = std::env::temp_dir().join(format!("kb-epub-lay-test-{}-{seq}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let path = dir.join("sample.epub");
        kb_reader::epub::write_sample_epub(&path, "认知与设计", "Sprout", Some([46, 94, 118])).unwrap();
        let (book, cover) = kb_reader::epub::open(&path).unwrap();
        assert!(book.has_cover && cover.is_some());
        let _ = std::fs::remove_dir_all(&dir);
        book
    }

    #[test]
    fn paginates_chapters_outline_cfi_round_trip_and_search() {
        let book = sample_book();
        let theme = kb_theme::load(&[]).expect("内置主题");
        let lay = paginate(&book, &theme, font_scale(0));

        // 3 章各有内容，分页至少 3 页，目录映射到各章首页。
        assert!(lay.sizes.len() >= 3);
        assert_eq!(lay.outline.len(), 3);
        assert!(lay.outline[0].page < lay.outline[1].page && lay.outline[1].page < lay.outline[2].page);

        // 每页 TextLayer 都有合法左下原点字符框，且都在虚拟纸面内。
        let [pw, ph] = theme.ui.read.epub_page;
        for p in 0..lay.sizes.len() as u32 {
            let layer = &lay.layers[&p];
            assert!(!layer.chars.is_empty());
            for c in &layer.chars {
                if c.rect[2] > 0.0 && c.rect[3] > 0.0 {
                    assert!(c.rect[0] >= 0.0 && c.rect[0] + c.rect[2] <= pw + 1.0);
                    assert!(c.rect[1] >= 0.0 && c.rect[1] + c.rect[3] <= ph + 1.0);
                }
            }
        }

        // 在第 2 章中搜中文关键词并模拟选区 → CFI → 改大字号重排后回解。
        let hits = lay.search("中文语境");
        assert_eq!(hits.len(), 1);
        let hit = &hits[0];
        let cfi = lay.cfi_at(hit.page, &hit.rects).expect("应命中块 CFI");
        assert!(cfi.starts_with("epubcfi("));

        // 放大字号后重排：页数可能增多，resolve_mark 仍能按 CFI + 原文精确定位。
        let big = paginate(&book, &theme, font_scale(4));
        let (resolved_page, resolved_rects) = big
            .resolve_mark(Some(&cfi), Some("中文语境"), Some("留下回到中文语境的坐标"), None, &[])
            .expect("改字号后应仍能解析 EPUB 摘录位置");
        assert!(!resolved_rects.is_empty());
        let resolved_hits = big.search("中文语境");
        assert_eq!(resolved_hits.len(), 1);
        assert_eq!(resolved_page, resolved_hits[0].page);
        assert_eq!(resolved_rects, resolved_hits[0].rects);
        assert_eq!(big.page_for_cfi(&cfi), Some(resolved_page));
    }

    #[test]
    fn font_scale_bounds_and_page_cfi_preserve_paragraph_across_repagination() {
        assert!((font_scale(-10) - 0.7).abs() < 1e-6);
        assert!((font_scale(0) - 1.0).abs() < 1e-6);
        assert!((font_scale(10) - 1.5).abs() < 1e-6);

        let book = sample_book();
        let theme = kb_theme::load(&[]).expect("内置主题");
        assert_ne!(theme_key(&theme, 0), theme_key(&theme, 1));
        assert_eq!(theme_key(&theme, 5), theme_key(&theme, 99));

        let normal = paginate(&book, &theme, font_scale(0));
        let ch2_page = normal.outline[1].page;
        let anchor_cfi = normal.page_cfi(ch2_page).expect("第 2 章首页应有块 CFI");

        let large = paginate(&book, &theme, font_scale(5));
        let mapped = large.page_for_cfi(anchor_cfi).expect("重排后应能定位原 CFI 所在页");
        assert_eq!(mapped, large.outline[1].page);
    }
}
