//! 书签丝带：从上边靠右垂下一条带燕尾缺口的丝带（填 accent），长度是 band。

use kb_theme::{FillMode, NodeStyle};

use super::{Decoration, Geo};
use crate::{draw::Rect, painter::Painter, path::polyline};

pub struct Ribbon;

fn on(b: &Geo) -> bool {
    b.band >= 1.0
}
fn width(b: &Geo) -> f32 {
    b.band * 0.34
}

impl Decoration for Ribbon {
    fn area(&self, a: Rect, b: &Geo) -> Rect {
        if on(b) { [a[0], a[1], a[2] - width(b) - b.pad * 0.4, a[3]] } else { a }
    }
    fn over(&self, p: &mut Painter, b: &Geo, s: &NodeStyle) {
        if !on(b) {
            return;
        }
        let x1 = b.rect[2] - b.pad;
        let x0 = x1 - width(b);
        // 丝带顶端略高出卡片上边一点，像从后面绕过来。
        let (y0, y1) = (b.rect[1] - b.pad * 0.2, b.rect[1] + b.band);
        let c = polyline(&[[x0, y0], [x1, y0], [x1, y1], [(x0 + x1) / 2.0, y1 - width(b) * 0.45], [x0, y1]], true);
        p.fill(&c, s.accent, FillMode::Solid, [0.0, 0.0]);
        p.line(&c, s.stroke.color, s.stroke.width * b.k * 0.8, [0.0, 0.0], 90);
    }
}
