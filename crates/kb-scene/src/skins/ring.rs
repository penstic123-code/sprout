//! 圆形徽章：外圈里再套一圈（内圈填 fill2、描 accent），间距 band，内容排在内圈里。

use kb_theme::{FillMode, NodeStyle};

use super::{Decoration, Geo, Info};
use crate::{draw::Rect, painter::Painter, path};

pub struct Ring;

fn on(b: &Geo) -> bool {
    b.band >= 1.0
}

impl Decoration for Ring {
    fn area(&self, a: Rect, b: &Geo) -> Rect {
        if on(b) { [a[0] + b.band, a[1] + b.band, a[2] - b.band, a[3] - b.band] } else { a }
    }
    fn inside(&self, p: &mut Painter, b: &Geo, s: &NodeStyle, _: &Info) {
        if !on(b) {
            return;
        }
        let [x0, y0, x1, y1] = b.rect;
        let inner = path::rect([x0 + b.band, y0 + b.band, x1 - b.band, y1 - b.band], b.r - b.band);
        p.fill(&inner, s.fill2, FillMode::Solid, [0.0, 0.0]);
        p.line(&inner, s.accent, s.stroke.width * b.k * 0.8, [0.0, 0.0], 100);
    }
}
