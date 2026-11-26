//! 页头：大标题（一半时字号 title_half）→ 元信息一行（几项之间空 meta_space）→ 空 body_gap 接正文。
//! 路径不在纸上：沉浸页把它放在纸外左上（kb-app page_shell.rs）。

use kb_theme::TextStyle;

use super::{Col, Doc, line_h, text};
use crate::{measure, painter::Painter};

/// 从 y 起画页头，返回占的高度（含到正文的空）。
pub fn paint(p: &mut Painter, c: &Col, doc: &Doc, half: bool, y0: f32) -> f32 {
    let (r, t, d) = (c.r, c.t, c.d);
    let mut y = y0;
    let title = TextStyle { size: if half { r.title_half } else { t.title.size }, ..t.title };
    y += text(p, &doc.title, &title, c.x, y, c.w) + r.meta_gap * d;
    if !doc.meta.is_empty() {
        let mut x = c.x;
        for m in &doc.meta {
            text(p, m, &t.small, x, y, c.x + c.w - x);
            x += (measure::width(m, t.small.size, t.small.tracking) + r.meta_space) * d;
        }
        y += line_h(&t.small, d);
    }
    y += r.body_gap * d;
    y - y0
}
