//! 引文（visual-language.md「纸卡片」摘录）：左上角一个大引号（字号 = band，正文的字体和字重，accent 色——一张卡上唯一的红），
//! 引文从引号下面排开。卡片级不写标题，正文自己排：第一段是引文本身（正文样式，皮肤给的是展示字号的宋体 600）；
//! 空行后的第二段当译句（第二档字 minor，皮肤给的是手写）；出处（tag，皮肤给的是宋体 600）右对齐压在右下内边距角上。
//! 远看（标签级，正文不显示）只有引号和标题，标题照常排在引号下面。

use kb_theme::{NodeStyle, Part, TextStyle};

use super::{Decoration, Geo, Info};
use crate::{
    draw::{Align, Rect},
    measure,
    painter::Painter,
    slots::{self, shown},
};

pub struct QuoteMark;

const MARK: &str = "\u{201C}";

fn on(b: &Geo) -> bool {
    b.band >= 1.0
}

/// 引文从哪一行起（屏幕像素）：引号的字框占半个 band 就到了引号字形的下沿。
fn text_top(b: &Geo) -> f32 {
    b.rect[1] + b.pad * 0.5 + b.band * 0.5
}

impl Decoration for QuoteMark {
    fn claims(&self, b: &Geo, s: &NodeStyle, _: &Info) -> &'static [Part] {
        if on(b) && shown(&s.body) { &[Part::Title, Part::Body, Part::Source] } else { &[] }
    }
    fn area(&self, a: Rect, b: &Geo, _: &NodeStyle, _: &Info) -> Rect {
        if on(b) { [a[0], text_top(b) - b.pad, a[2], a[3]] } else { a }
    }
    fn over(&self, p: &mut Painter, b: &Geo, s: &NodeStyle, i: &Info) {
        if !on(b) {
            return;
        }
        let [x0, y0, x1, y1] = b.rect;
        let (x, w) = (x0 + b.pad, x1 - x0 - b.pad * 2.0);
        // 字号 = band（尺寸单位），所以引号跟着卡片缩放。
        let ts = TextStyle { size: b.band / b.k, line_height: 1.0, color: s.accent, opacity: 1.0, ..s.body };
        p.text(MARK, &ts, x, y0 + b.pad * 0.5, b.band, Align::Start, 1.0);
        if !shown(&s.body) {
            return;
        }
        let c = i.content;
        let (quote, gloss) = c.body.split_once("\n\n").unwrap_or((&c.body, ""));
        let mut y = text_top(b);
        y += p.text(quote, &s.body, x, y, w, Align::Start, s.body.max_lines);
        if !gloss.is_empty() {
            y += slots::gap(b.pad);
            p.text(gloss, &s.minor, x, y, w, Align::Start, s.minor.max_lines);
        }
        if !c.source.is_empty() {
            let by = format!("— {}", c.source);
            let bw = (measure::width(&by, s.tag.size, s.tag.tracking) * b.k).min(w);
            p.text(&by, &s.tag, x1 - b.pad - bw, y1 - b.pad - s.tag.size * s.tag.line_height * b.k, bw + s.tag.size * b.k, Align::Start, 1.0);
        }
    }
}
