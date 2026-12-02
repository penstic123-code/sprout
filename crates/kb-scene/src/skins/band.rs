//! 色带页眉：顶部一条 band 高的实心带（fill2，跟着上边圆角），标题反白写在带里（字色取卡片底色）——编辑排版里的栏目条。

use std::f32::consts::PI;

use kb_theme::{FillMode, NodeStyle, Part, TextStyle};

use crate::measure;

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

/// 色带的高：标题折成几行就长到几行高，上下留白取主题 band 比一行字高多出来的那份（一行时正好是 band），长标题不会掉到带子外面。
/// 节点几何（node.rs `geometry`）一处算好写进 `Geo::band`，内容区、编辑框、画带用的都是这个高。
pub fn fit(b: &Geo, s: &NodeStyle, title: &str) -> f32 {
    if !on(b) {
        return b.band;
    }
    let lh = s.title.line(b.k);
    (b.band - lh).max(0.0) + lh * rows(b, s, title) as f32
}

/// 标题在带里折几行（至少一行）。
fn rows(b: &Geo, s: &NodeStyle, title: &str) -> usize {
    let ts = &s.title;
    measure::wrap(title, ts.size, ts.tracking, (b.w - b.pad * 2.0) / b.k, usize::MAX).len().max(1)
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
        // 带高已按行数长好（fit）：写满所有行，上下留白各一半。
        let rows = rows(b, s, &c.content.title);
        p.text(&c.content.title, &ts, x0 + b.pad, y0 + (b.band - lh * rows as f32) / 2.0, x1 - x0 - b.pad * 2.0, Align::Start, rows as f32);
    }
}
