//! 引号装饰：左上角画一枚大引号（字号 = band，accent 色），把内容区往下让开引号高度；
//! 其余标题、清单、正文、图片、出处仍由 slots.rs 正常排版；仅在旧版无标题纯引文卡上隐去空标题。

use kb_theme::{NodeStyle, Part, TextStyle};

use super::{Decoration, Geo, Info};
use crate::{
    draw::{Align, Rect},
    painter::Painter,
    slots::shown,
};

pub struct QuoteMark;

const MARK: &str = "\u{201C}";

fn on(b: &Geo) -> bool {
    b.band >= 1.0
}

/// 内容从哪一行起（屏幕像素）：引号的字框占半个 band 即到字形下沿。
fn text_top(b: &Geo) -> f32 {
    b.rect[1] + b.pad * 0.5 + b.band * 0.5
}

impl Decoration for QuoteMark {
    fn claims(&self, b: &Geo, s: &NodeStyle, i: &Info) -> &'static [Part] {
        // 旧版无标题纯引文卡不画灰色"无标题"；其余任意卡片（含标题、清单、正文）照常由 slots.rs 全部画出。
        if on(b) && shown(&s.body) && i.content.title.is_empty() && !i.content.body.is_empty() {
            &[Part::Title]
        } else {
            &[]
        }
    }
    fn area(&self, a: Rect, b: &Geo, _: &NodeStyle, _: &Info) -> Rect {
        if on(b) { [a[0], text_top(b) - b.pad, a[2], a[3]] } else { a }
    }
    fn over(&self, p: &mut Painter, b: &Geo, s: &NodeStyle, _: &Info) {
        if !on(b) {
            return;
        }
        let [x0, y0, _, _] = b.rect;
        let x = x0 + b.pad;
        // 字号 = band（尺寸单位），引号跟着卡片缩放。
        let ts = TextStyle { size: b.band / b.k, line_height: 1.0, color: s.accent, opacity: 1.0, ..s.body };
        p.text(MARK, &ts, x, y0 + b.pad * 0.5, b.band, Align::Start, 1.0);
    }
}
