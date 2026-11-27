//! 页头：大标题（一半时字号 title_half）→ 元信息一行（聚焦看只有标题，空 meta_gap 就接正文）（日期、功能名，行末区域色签；几项之间空 meta_space）→ 空 body_gap 接正文。
//! 路径不在纸上：沉浸页把它放在纸外左上（kb-app page_shell.rs）。

use kb_theme::TextStyle;

use super::{Col, Doc, Mode, fill, text};
use crate::{draw::Align, measure, painter::Painter};

/// 从 y 起画页头，返回占的高度（含到正文的空）。
pub fn paint(p: &mut Painter, c: &Col, doc: &Doc, mode: Mode, y0: f32) -> f32 {
    let (r, t, d) = (c.r, c.t, c.d);
    let mut y = y0;
    let title = TextStyle { size: if mode == Mode::Half { r.title_half } else { t.title.size }, ..t.title };
    y += p.title(&doc.title, &title, c.x, y, c.w, Align::Start, f32::INFINITY) + r.meta_gap * d;
    // 聚焦看是一张放大的卡：标题下面直接接正文。
    if mode == Mode::Focus {
        return y - y0;
    }
    if !doc.meta.is_empty() || doc.region.is_some() {
        let mut x = c.x;
        for m in &doc.meta {
            text(p, m, &t.small, x, y, c.x + c.w - x);
            x += (measure::width(m, t.small.size, t.small.tracking) + r.meta_space) * d;
        }
        // 区域色签：色块 + 区域名；区域没写色板就只写名字。
        if let Some((name, color)) = &doc.region {
            if let Some(color) = color {
                let [w, h] = r.chip.map(|v| v * d);
                let top = y + (t.small.line(d) - h) / 2.0;
                fill(p, [x, top, x + w, top + h], r.chip_radius * d, *color);
                x += w + r.chip_gap * d;
            }
            text(p, name, &t.small, x, y, c.x + c.w - x);
        }
        y += t.small.line(d);
    }
    y += r.body_gap * d;
    y - y0
}
