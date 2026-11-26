//! 想法卡的那一处红（visual-language.md「纸卡片」）：正文只有一句、按标题字号一行放得下时，这一句就是卡上"想说的话"——
//! 手写、标题字号、红（accent）、居中，底边离纸底 band（写在下面，图和标题在上）；
//! 否则正文照常排，标题下一笔红色笔刷线（画的线，标题这一行字宽的 0.6，略斜、从左边起笔）。只在卡片级（正文显示时）画。

use kb_theme::{NodeStyle, Part, TextStyle};

use super::{Decoration, Geo, Info};
use crate::{
    draw::{Align, Rect},
    measure,
    painter::Painter,
    path::polyline,
    slots::shown,
};

pub struct Say;

/// 这张卡的正文是不是"一句、一行放得下"（宽 = 纸宽减两边内边距，和内容区同宽）。
fn one(b: &Geo, s: &NodeStyle, i: &Info) -> bool {
    let body = &i.content.body;
    shown(&s.body) && !body.is_empty() && !body.contains('\n') && measure::width(body, s.title.size, s.title.tracking) * b.k <= b.rect[2] - b.rect[0] - b.pad * 2.0
}

/// 那一句的顶（屏幕像素）：底边离纸底 band。
fn top(b: &Geo, s: &NodeStyle) -> f32 {
    b.rect[3] - b.band - s.title.size * s.title.line_height * b.k
}

impl Decoration for Say {
    fn claims(&self, b: &Geo, s: &NodeStyle, i: &Info) -> &'static [Part] {
        if one(b, s, i) { &[Part::Body] } else { &[] }
    }
    fn area(&self, a: Rect, b: &Geo, s: &NodeStyle, i: &Info) -> Rect {
        if one(b, s, i) { [a[0], a[1], a[2], a[3].min(top(b, s))] } else { a }
    }
    fn over(&self, p: &mut Painter, b: &Geo, s: &NodeStyle, i: &Info) {
        if !one(b, s, i) {
            return;
        }
        let ts = TextStyle { color: s.accent, ..s.title };
        let [x0, _, x1, _] = b.rect;
        p.text(&i.content.body, &ts, (x0 + x1) / 2.0, top(b, s), x1 - x0 - b.pad * 2.0, Align::Center, 1.0);
    }
    fn title_mark(&self, p: &mut Painter, b: &Geo, s: &NodeStyle, i: &Info, line: Rect, _room: [f32; 2]) {
        if !shown(&s.body) || one(b, s, i) {
            return;
        }
        let lh = line[3] - line[1];
        let (x, y, w) = (line[0], line[3] + lh * 0.12, (line[2] - line[0]) * 0.6);
        let width = p.pencil.doodle_width * p.k;
        p.brush(&polyline(&[[x, y + lh * 0.04], [x + w, y - lh * 0.03]], false), s.accent, width, 90);
    }
}
