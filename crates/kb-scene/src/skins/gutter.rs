//! 代码卡：左边一条 band 宽的行号栏（fill2 桌面色：纸上挖了个洞看见桌面），分隔线 + 行号，行距和正文一样。

use std::f32::consts::PI;

use kb_theme::{FillMode, NodeStyle, TextStyle};

use super::{Decoration, Geo, Info};
use crate::{
    draw::{Align, Rect},
    painter::Painter,
    path::{Contour, polyline},
    slots::shown,
};

pub struct Gutter;

fn on(b: &Geo) -> bool {
    b.band >= 1.0
}

impl Decoration for Gutter {
    fn area(&self, a: Rect, b: &Geo, _: &NodeStyle, _: &Info) -> Rect {
        if on(b) { [b.rect[0] + b.band, a[1], a[2], a[3]] } else { a }
    }
    fn inside(&self, p: &mut Painter, b: &Geo, s: &NodeStyle, c: &Info) {
        if !on(b) {
            return;
        }
        let [x0, y0, _, y1] = b.rect;
        let (r, x) = (b.r.min(b.band), x0 + b.band);
        let mut strip = Contour::new(x, y0);
        strip.line(x, y1).line(x0 + r, y1).arc(x0 + r, y1 - r, r, PI / 2.0, PI);
        strip.line(x0, y0 + r).arc(x0 + r, y0 + r, r, PI, PI * 1.5);
        p.fill(&strip.close().done(), s.fill2, FillMode::Solid);
        p.line(&polyline(&[[x, y0], [x, y1]], false), s.stroke.color, s.stroke.width * b.k * 0.6, [0.0, 0.0], 130);
        if !shown(&s.body) || c.text_alpha <= 0.0 {
            return;
        }
        let lh = s.body.line(b.k);
        if lh <= 0.5 || !lh.is_finite() {
            return;
        }
        let ts = TextStyle { opacity: s.tag.opacity * c.text_alpha, line_height: s.body.size * s.body.line_height / s.tag.size, ..s.tag };
        let mut y = y0 + b.r * 0.29 + b.pad;
        let mut i = 1;
        while y + lh < y1 - b.pad * 0.5 {
            p.text(&i.to_string(), &ts, x0 + b.band / 2.0, y, b.band, Align::Center, 1.0);
            y += lh;
            i += 1;
        }
    }
}
