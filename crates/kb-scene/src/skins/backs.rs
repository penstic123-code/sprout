//! 叠放卡组：后面露出两张往右上错开的卡（填 fill2），代表一组。错开的距离是 band。

use kb_theme::{FillMode, NodeStyle};

use super::{Decoration, Geo};
use crate::{draw::Rect, painter::Painter, path};

pub struct Backs;

fn on(b: &Geo) -> bool {
    b.band >= 0.5
}

impl Decoration for Backs {
    fn rect(&self, r: Rect, b: &Geo) -> Rect {
        if on(b) { [r[0], r[1] + b.band * 2.0, r[2] - b.band * 2.0, r[3]] } else { r }
    }
    fn under(&self, p: &mut Painter, b: &Geo, s: &NodeStyle) {
        if !on(b) {
            return;
        }
        for i in [2.0, 1.0] {
            let (dx, dy) = (b.band * i, -b.band * i);
            let c = path::rect([b.rect[0] + dx, b.rect[1] + dy, b.rect[2] + dx, b.rect[3] + dy], b.r);
            p.fill(&c, s.fill2, FillMode::Solid, [0.0, 0.0]);
            p.line(&c, s.stroke.color, s.stroke.width * b.k * 0.8, [0.0, 0.0], 110 + i as u32);
        }
    }
}
