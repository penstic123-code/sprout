//! 页头：大标题（一半时字号 title_half）→ 元信息一行（聚焦看只有标题，空 meta_gap 就接正文）（日期、功能名，行末区域色签；几项之间空 meta_space）→ 空 body_gap 接正文。
//! 标题和正文一样交给 kb-text 真排（mod.rs `body`）：编辑页上能点、能打字，空标题画灰的"无标题"（Theme::shown_title），打了字就换成字。
//! 路径不在纸上：沉浸页把它放在纸外左上（kb-app page_shell.rs）。

use kb_theme::TextStyle;

use super::{Col, Doc, Mode, body, fill, text};
use crate::{measure, painter::Painter};

/// 从 y 起画页头（标题是 title：编辑中的字或 doc 的），返回占的高度（含到正文的空）和标题那段字的高。
/// 标题那段字的排法记进 c.slot（c.field 有光标就画光标）。
pub fn paint(p: &mut Painter, c: &Col, doc: &Doc, title: &str, mode: Mode, y0: f32) -> (f32, f32) {
    let (r, t, d) = (c.r, c.t, c.d);
    let mut y = y0;
    let (shown, fade) = p.theme.shown_title(title);
    let ts = TextStyle { size: if mode == Mode::Half { r.title_half } else { t.title.size }, opacity: t.title.opacity * fade, ..t.title };
    // 聚焦看保留卡片上的标题装饰（荧光笔 / 下划线）：先干排取每行高宽，压在字下面画，再真正出字。
    if mode == Mode::Focus && !p.dry {
        p.dry = true;
        let (_, rows) = body(p, c, shown, &[], &ts, c.x, y, c.w);
        p.dry = false;
        let hk = ts.size / c.paper.title.size.max(1.0) * d;
        for row in rows.iter() {
            let lw = (row[2] * d).min(c.w);
            let lh = (row[1] - row[0]) * d;
            crate::decor::line_marks(p.out, &c.paper.hl, [c.x, lw], [y + row[0] * d, lh], hk, p.opacity);
        }
    }
    let (title_h, _) = body(p, c, shown, &[], &ts, c.x, y, c.w);
    y += title_h + r.meta_gap * d;
    // 聚焦看是一张放大的卡：标题下面直接接正文。
    if mode == Mode::Focus {
        return (y - y0, title_h);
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
    (y - y0, title_h)
}
