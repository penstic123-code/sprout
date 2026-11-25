//! 问题卡右下角一个大号的"？"：正文的字体（宋体），字号 = band，颜色 = fill2（很淡的墨），
//! 当作排版元素压在纸上、字的下面（inside 钩子）。不占内容区。只在卡片级画。

use kb_theme::{NodeStyle, TextStyle};

use super::{Decoration, Geo, Info};
use crate::{draw::Align, painter::Painter, slots::shown};

pub struct Watermark;

const MARK: &str = "？";

impl Decoration for Watermark {
    fn inside(&self, p: &mut Painter, b: &Geo, s: &NodeStyle, _: &Info) {
        if b.band < 1.0 || !shown(&s.body) {
            return;
        }
        let [_, _, x1, y1] = b.rect;
        let ts = TextStyle { size: b.band / b.k, line_height: 1.0, color: s.fill2, opacity: 1.0, weight: 400.0, ..s.body };
        p.text(MARK, &ts, x1 - b.band - b.pad * 0.4, y1 - b.band - b.pad * 0.4, b.band * 1.1, Align::Start, 1.0);
    }
}
