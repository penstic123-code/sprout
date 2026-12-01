//! 搜索结果的一条：行首内嵌色小块（里面一枚种类图标）+ 标题 + 一行摘要。命中的字只加重（标题），摘要里再加下划线；
//! 当前条 = 卡面 + 棱 + e1（部件 search_row 的 selected 状态）。点了发 Clicked(id)。

use std::ops::Range;

use kb_scene::draw::{Align, Span};
use kb_theme::NodeStyle;

use crate::{Event, Flags, Icon, Id, geom, ui::Ui};

/// 一条结果的内容；marks 是命中的字节范围（标题里的、摘要里的）。
pub struct Found<'a> {
    pub title: &'a str,
    /// 乘到标题透明度上（空标题的"无标题"淡成灰；有字给 1）。
    pub title_fade: f32,
    pub snippet: &'a str,
    pub title_marks: &'a [Range<usize>],
    pub snippet_marks: &'a [Range<usize>],
    /// 右边的区域小签；空 = 不画（没摆在白板上的卡、会话）。
    pub tag: &'a str,
    /// 区域名前面的色签颜色；None = 区域没写色板，只写名字。
    pub tag_color: Option<[f32; 4]>,
}

fn spans(marks: &[Range<usize>], underline: bool) -> Vec<Span> {
    marks.iter().map(|r| Span { range: r.clone(), bold: true, italic: false, underline, strike: false, mono: false, color: None, bg: None, line: None }).collect()
}

impl Ui<'_> {
    pub fn search_row(&mut self, id: Id, rect: crate::Rect, icon: Icon, f: &Found, selected: bool) {
        let (r, drawn, s) = self.pressable(id, rect, "search_row", Flags { selected, disabled: false });
        let (d, pad) = (self.dpr, s.padding * self.dpr);
        let swatch = self.look("search_swatch", 0);
        let side = swatch.size[0] * d;
        let cy = geom::center(drawn)[1];
        let lead = [drawn[0] + pad, cy - side / 2.0, drawn[0] + pad + side, cy + side / 2.0];
        self.draw_box(id.part("swatch"), lead, &swatch);
        self.draw_icon(icon, lead, swatch.title.color.alpha(swatch.title.opacity));
        let x = lead[2] + pad;
        // 小签占行尾一列（宽取 [ui.search_tag] size[0]），标题和摘要让出这一列。
        let tag = self.look("search_tag", 0);
        let tag_w = if f.tag.is_empty() { 0.0 } else { tag.size[0] * d };
        let right = drawn[2] - pad - tag_w;
        self.draw_text([right, drawn[1], drawn[2] - pad, drawn[3]], 0.0, f.tag, &tag.title, tag.opacity, Align::Start);
        if let (false, Some(color)) = (f.tag.is_empty(), f.tag_color) {
            let chip = self.look("search_chip", 0);
            let [w, h] = chip.size.map(|v| v * d);
            let x1 = right - chip.padding * d;
            self.draw_box(id.part("chip"), [x1 - w, cy - h / 2.0, x1, cy + h / 2.0], &NodeStyle { fill: kb_theme::Rgba(color), ..chip });
        }
        // 两行字（标题、摘要）作为一块，在行里垂直居中；两行高度之外剩下的空，上、中、下各一份（中间半份）。
        let snippet = self.look("search_snippet", 0);
        let (h1, h2) = (s.title.line(d), snippet.title.line(d));
        let gap = ((geom::height(drawn) - h1 - h2) / 3.0).max(0.0);
        let y = drawn[1] + gap;
        self.draw_spans([x, y, right, y + h1], 0.0, f.title, &s.title, s.opacity * f.title_fade, Align::Start, spans(f.title_marks, false));
        self.draw_spans([x, y + h1 + gap * 0.5, right, y + h1 + gap * 0.5 + h2], 0.0, f.snippet, &snippet.title, s.opacity, Align::Start, spans(f.snippet_marks, true));
        if r.clicked {
            self.emit(Event::Clicked(id));
        }
    }
}
