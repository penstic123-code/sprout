//! 色带页眉：顶部一条 band 高的实心带（fill2，跟着上边圆角），标题反白写在带里（字色取卡片底色）——编辑排版里的栏目条。

use std::f32::consts::PI;

use kb_theme::{FillMode, NodeStyle, Part, TextStyle};

use super::{Decoration, Geo, Info};
use crate::{
    draw::{Align, Rect},
    painter::Painter,
    path::Contour,
};

pub struct Band;

fn on(b: &Geo) -> bool {
    b.band >= 1.0
}

impl Decoration for Band {
    fn claims(&self, b: &Geo, _: &NodeStyle, _: &Info) -> &'static [Part] {
        if on(b) { &[Part::Title] } else { &[] }
    }
    fn area(&self, a: Rect, b: &Geo, _: &NodeStyle, _: &Info) -> Rect {
        if on(b) { [a[0], b.rect[1] + b.band, a[2], a[3]] } else { a }
    }
    fn inside(&self, p: &mut Painter, b: &Geo, s: &NodeStyle, c: &Info) {
        if !on(b) {
            return;
        }
        let [x0, y0, x1, _] = b.rect;
        let (r, y) = (b.r, y0 + b.band);
        let mut shape = Contour::new(x0, y);
        shape.line(x0, y0 + r).arc(x0 + r, y0 + r, r, PI, PI * 1.5);
        shape.line(x1 - r, y0).arc(x1 - r, y0 + r, r, -PI / 2.0, 0.0).line(x1, y);
        p.fill(&shape.close().done(), s.fill2, FillMode::Solid);
        if c.text_alpha <= 0.0 {
            return;
        }
        let lh = s.title.line(b.k);
        let ts = TextStyle { opacity: s.title.opacity * c.text_alpha, ..s.title };
        p.text(&c.content.title, &ts, x0 + b.pad, y0 + (b.band - lh) / 2.0, x1 - x0 - b.pad * 2.0, Align::Start, 1.0);
    }
}
