//! 拍立得：四周白边，下边特别宽（band），照片窗口里放图片或正文，标题写在宽下边里当图注。

use kb_theme::{FillMode, NodeStyle, Part};

use super::{Decoration, Geo, Info};
use crate::{
    draw::{Align, Rect},
    painter::Painter,
    path,
};

pub struct Frame;

fn on(b: &Geo) -> bool {
    b.band >= 1.0
}

fn window(b: &Geo) -> Rect {
    [b.rect[0] + b.pad, b.rect[1] + b.pad, b.rect[2] - b.pad, b.rect[3] - b.band]
}

impl Decoration for Frame {
    fn claims(&self, b: &Geo) -> &'static [Part] {
        if on(b) { &[Part::Title] } else { &[] }
    }
    fn area(&self, a: Rect, b: &Geo) -> Rect {
        if on(b) { window(b) } else { a }
    }
    fn inside(&self, p: &mut Painter, b: &Geo, s: &NodeStyle, c: &Info) {
        if !on(b) {
            return;
        }
        let [x0, y0, x1, y1] = window(b);
        p.fill(&path::rect([x0, y0, x1, y1], b.pad * 0.15), s.fill2, FillMode::Solid, [0.0, 0.0]);
        let lh = s.title.size * s.title.line_height * b.k;
        p.text(&c.content.title, &s.title, (x0 + x1) / 2.0, y1 + (b.band - lh) / 2.0, x1 - x0, Align::Center, 1.0);
    }
}
