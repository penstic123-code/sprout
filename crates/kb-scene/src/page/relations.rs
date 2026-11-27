//! 关系：几行小字，前面一道细线（纸的 sep）。每行是类别词（小字）+ 名字（可点，之间写 rel_sep）；放不下折到下一行、和第一个名字对齐。
//! 建议关系的名字再淡一档（[ui.page] suggested）。没有胶囊、没有图标。每个名字的屏幕矩形报给调用方，点了打开那张卡。

use kb_domain::Id;
use kb_theme::TextStyle;

use super::{Col, doc::Group, line, text};
use crate::{draw::Rect, measure, painter::Painter};

/// 从 y 起画关系（没有就不占地方），返回高度；画出来的名字（不是只量的那遍）记进 links。
pub fn paint(p: &mut Painter, c: &Col, groups: &[Group], y0: f32, links: &mut Vec<(Rect, Id)>) -> f32 {
    if groups.is_empty() {
        return 0.0;
    }
    let (t, r, d) = (c.t, c.r, c.d);
    let mut y = y0 + r.rel_gap * d;
    let sep = c.paper.sep;
    line(p, vec![[c.x, y], [c.x + c.w, y]], sep.color, sep.width * d);
    y += r.rel_pad * d;
    // 类别词和名字同一个行高，排在同一行框里。
    let key = TextStyle { line_height: t.rel.line_height, ..t.small };
    let row = t.rel.line(d);
    let width = |s: &str, ts: &TextStyle| measure::width(s, ts.size, ts.tracking) * d;
    let right = c.x + c.w;
    for g in groups {
        text(p, &g.word, &key, c.x, y, c.w);
        let start = c.x + width(&g.word, &key) + r.rel_key_gap * d;
        let mut x = start;
        for (k, it) in g.items.iter().enumerate() {
            if k > 0 {
                text(p, &r.rel_sep, &key, x, y, right - x);
                x += width(&r.rel_sep, &key);
            }
            let (name, fade) = p.theme.shown_title(&it.title);
            let ts = TextStyle { opacity: t.rel.opacity * fade * if it.suggested { r.suggested } else { 1.0 }, ..t.rel };
            let w = width(name, &ts);
            if x + w > right && x > start {
                (x, y) = (start, y + row);
            }
            text(p, name, &ts, x, y, right - x);
            if !p.dry {
                links.push(([x, y, x + w.min(right - x), y + row], it.node));
            }
            x += w;
        }
        y += row;
    }
    y - y0
}
