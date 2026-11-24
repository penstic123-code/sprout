//! 文件夹：主体往下让出 band，左上方凸起一个圆角标签页（填 fill2），标题写在标签页里。

use std::f32::consts::PI;

use kb_theme::{FillMode, NodeStyle, Part};

use super::{Decoration, Geo, Info};
use crate::{
    draw::{Align, Rect},
    painter::Painter,
    path::Contour,
};

pub struct Tab;

fn on(b: &Geo) -> bool {
    b.band >= 1.0
}

/// 沿上边从左往右走时插入的标签页轮廓；起点是主体上边左端圆角结束处。返回标签页左右两端。
fn tab(c: &mut Contour, b: &Geo) -> (f32, f32) {
    let (y, th) = (b.rect[1], b.band);
    let tx0 = b.rect[0] + b.r;
    let tx1 = tx0 + b.w * 0.46;
    let tr = b.r.min(th / 2.0);
    c.line(tx0, y - th + tr).arc(tx0 + tr, y - th + tr, tr, PI, PI * 1.5);
    c.line(tx1 - tr, y - th).arc(tx1 - tr, y - th + tr, tr, -PI / 2.0, 0.0);
    c.line(tx1, y);
    (tx0, tx1)
}

impl Decoration for Tab {
    fn claims(&self, b: &Geo) -> &'static [Part] {
        if on(b) { &[Part::Title] } else { &[] }
    }
    fn rect(&self, r: Rect, b: &Geo) -> Rect {
        if on(b) { [r[0], r[1] + b.band, r[2], r[3]] } else { r }
    }
    fn top(&self, c: &mut Contour, b: &Geo) {
        if on(b) {
            tab(c, b);
        }
    }
    fn inside(&self, p: &mut Painter, b: &Geo, s: &NodeStyle, c: &Info) {
        if !on(b) {
            return;
        }
        let mut shape = Contour::new(b.rect[0] + b.r, b.rect[1]);
        let (tx0, tx1) = tab(&mut shape, b);
        p.fill(&shape.close().done(), s.fill2, FillMode::Solid, [0.0, 0.0]);
        let lh = s.title.size * s.title.line_height * b.k;
        p.text(&c.content.title, &s.title, tx0 + b.pad * 0.6, b.rect[1] - b.band + (b.band - lh) / 2.0, tx1 - tx0 - b.pad, Align::Start, 1.0);
    }
}
