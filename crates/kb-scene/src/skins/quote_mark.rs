//! 引文框：左上角一个大引号（字号 = band），左边一条竖线，内容往右下让开。

use kb_theme::{NodeStyle, TextStyle};

use super::{Decoration, Geo, Info};
use crate::{
    draw::{Align, Rect},
    painter::Painter,
    path::polyline,
};

pub struct QuoteMark;

const MARK: &str = "\u{201C}";

fn on(b: &Geo) -> bool {
    b.band >= 1.0
}

impl Decoration for QuoteMark {
    fn area(&self, a: Rect, b: &Geo) -> Rect {
        if on(b) { [a[0] + b.pad * 0.9, a[1] + b.band * 0.5, a[2], a[3]] } else { a }
    }
    fn over(&self, p: &mut Painter, b: &Geo, s: &NodeStyle, _: &Info) {
        if !on(b) {
            return;
        }
        let [x0, y0, _, y1] = b.rect;
        // 字号 = band（尺寸单位），所以引号跟着卡片缩放。
        let ts = TextStyle { size: b.band / b.k, line_height: 1.0, color: s.accent, opacity: 1.0, ..s.title };
        p.text(MARK, &ts, x0 + b.pad * 0.6, y0 + b.pad * 0.2, b.band, Align::Start, 1.0);
        let x = x0 + b.pad * 0.9;
        p.line(&polyline(&[[x, y0 + b.band * 0.95], [x, y1 - b.pad]], false), s.accent, s.stroke.width * b.k, [0.0, 0.0], 125);
    }
}
