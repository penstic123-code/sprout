//! 页头：路径小字（嵌套空间面包屑那一串名字）→ 手写大标题（一半时字号 title_half）→ 元信息一行（几项之间空 meta_space）→ 一道短粗墨线（标题和正文的分界，墨色取纸的 rule）。

use kb_theme::TextStyle;

use super::{Col, Doc, fill, line_h, text};
use crate::{measure, painter::Painter};

/// 从 y 起画页头，返回占的高度（含墨线下面的空）。
pub fn paint(p: &mut Painter, c: &Col, doc: &Doc, half: bool, y0: f32) -> f32 {
    let (r, t, d) = (c.r, c.t, c.d);
    let mut y = y0;
    if !doc.crumbs.is_empty() {
        y += text(p, &doc.crumbs.join(&r.crumb_sep), &t.small, c.x, y, c.w) + r.crumb_gap * d;
    }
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
    y += r.rule_before * d;
    fill(p, [c.x, y, c.x + r.rule[0] * d, y + r.rule[1] * d], 0.0, c.paper.rule.color);
    y += (r.rule[1] + r.rule_after) * d;
    y - y0
}
