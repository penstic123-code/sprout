//! 编辑中的一段字：光标、选区、输入法组字的范围，和它此刻的排版（parley 的 Selection 直接在排版上走）。
//! 字本身不在这里：调用方持有文字和行内样式，改完交一份新的 `Style` 来重排，再按字节放光标。所以这里不懂 Markdown。
//! 坐标都是排版单位、相对这段字的左上角；调用方乘缩放、加上字在屏幕上的位置。

use std::ops::Range;

use parley::{Affinity, BoundingBox, Cursor, Layout, Selection};

use crate::{Ink, Style, Typesetter};

/// 方向键、Home / End 这类移动。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Move {
    Left,
    Right,
    WordLeft,
    WordRight,
    Up,
    Down,
    LineStart,
    LineEnd,
}

pub struct Field {
    layout: Layout<Ink>,
    sel: Selection,
    /// 输入法正在组的字在文字里的范围（已经插在文字里，画下划线、提交时整段换掉）。
    pub compose: Option<Range<usize>>,
    /// 一行的高（空段落也占一行）。
    line: f32,
    width: f32,
}

fn rect(b: BoundingBox) -> [f32; 4] {
    [b.x0 as f32, b.y0 as f32, b.x1 as f32, b.y1 as f32]
}

impl Field {
    /// 排好 s，光标放在字节 at。
    pub fn new(ts: &mut Typesetter, s: &Style, at: usize) -> Self {
        let layout = ts.layout(s);
        let sel = Selection::from_byte_index(&layout, at, Affinity::Downstream);
        Self { layout, sel, compose: None, line: s.size * s.line_height, width: s.max_width }
    }

    /// 文字或排法变了：重排，选区按字节换到 range（anchor..focus）。
    pub fn relayout(&mut self, ts: &mut Typesetter, s: &Style, range: Range<usize>) {
        self.layout = ts.layout(s);
        (self.line, self.width) = (s.size * s.line_height, s.max_width);
        self.select(range);
    }

    /// 选中 anchor..focus（相等就是光标）。
    pub fn select(&mut self, r: Range<usize>) {
        let at = |i| Cursor::from_byte_index(&self.layout, i, Affinity::Downstream);
        self.sel = Selection::new(at(r.start), at(r.end));
    }

    /// 选中的字节范围（从小到大）。
    pub fn range(&self) -> Range<usize> {
        self.sel.text_range()
    }

    /// 光标（focus）在第几个字节。
    pub fn focus(&self) -> usize {
        self.sel.focus().index()
    }

    pub fn anchor(&self) -> usize {
        self.sel.anchor().index()
    }

    /// 走一步；extend 时拉选区。上下键在第一行 / 最后一行再走就出了这段：返回 false，光标不动（调用方换到相邻的块）。
    pub fn step(&mut self, m: Move, extend: bool) -> bool {
        let l = &self.layout;
        let line = self.line_index();
        let last = l.len().saturating_sub(1);
        self.sel = match m {
            Move::Up if line == 0 => return false,
            Move::Down if line >= last => return false,
            Move::Left => self.sel.previous_visual(l, extend),
            Move::Right => self.sel.next_visual(l, extend),
            Move::WordLeft => self.sel.previous_visual_word(l, extend),
            Move::WordRight => self.sel.next_visual_word(l, extend),
            Move::Up => self.sel.previous_line(l, extend),
            Move::Down => self.sel.next_line(l, extend),
            Move::LineStart => self.sel.line_start(l, extend),
            Move::LineEnd => self.sel.line_end(l, extend),
        };
        true
    }

    /// 光标在第几行（排出来的行，含自动折行）。
    fn line_index(&self) -> usize {
        let y = self.sel.focus().geometry(&self.layout, 0.0).y0 as f32;
        self.layout.lines().position(|ln| y < ln.metrics().block_max_coord).unwrap_or(self.layout.len().saturating_sub(1))
    }

    /// 点在 (x, y)：放光标；extend（Shift、按住拖）时拉选区。
    pub fn point(&mut self, x: f32, y: f32, extend: bool) {
        self.sel = if extend { self.sel.extend_to_point(&self.layout, x, y) } else { Selection::from_point(&self.layout, x, y) };
    }

    /// 双击：选中点到的词。
    pub fn word(&mut self, x: f32, y: f32) {
        self.sel = Selection::word_from_point(&self.layout, x, y);
    }

    /// 光标的细矩形（宽 w）。
    pub fn caret(&self, w: f32) -> [f32; 4] {
        rect(self.sel.focus().geometry(&self.layout, w))
    }

    /// 选区每一行一个矩形（光标时是空的）。
    pub fn selection(&self) -> Vec<[f32; 4]> {
        self.sel.geometry(&self.layout).into_iter().map(|(b, _)| rect(b)).collect()
    }

    /// 组字范围每一行一个矩形（画下划线）。
    pub fn composing(&self) -> Vec<[f32; 4]> {
        let Some(r) = self.compose.clone() else { return Vec::new() };
        let at = |i| Cursor::from_byte_index(&self.layout, i, Affinity::Downstream);
        Selection::new(at(r.start), at(r.end)).geometry(&self.layout).into_iter().map(|(b, _)| rect(b)).collect()
    }

    /// 排出来多高；空段落也有一行。
    pub fn height(&self) -> f32 {
        self.layout.height().max(self.line)
    }

    /// 折行宽（排版单位）。
    pub fn width(&self) -> f32 {
        self.width
    }
}
