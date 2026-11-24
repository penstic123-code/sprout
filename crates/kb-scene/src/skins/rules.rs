//! 索引卡：标题下一条醒目的页眉线（accent），下面是浅色横线，行距和正文行高一样，字正好压在线上。

use kb_theme::NodeStyle;

use super::{Decoration, Geo, Info};
use crate::{painter::Painter, path::polyline, slots::shown};

pub struct Rules;

impl Decoration for Rules {
    fn inside(&self, p: &mut Painter, b: &Geo, s: &NodeStyle, _: &Info) {
        if !shown(&s.body) {
            return;
        }
        let [x0, _, x1, y1] = b.rect;
        let lh = s.body.size * s.body.line_height * b.k;
        let gap = b.pad * 0.45;
        let top = b.rect[1] + b.r * 0.29 + b.pad + s.title.size * s.title.line_height * b.k + gap;
        let w = s.stroke.width * b.k;
        p.line(&polyline(&[[x0, top - gap / 2.0], [x1, top - gap / 2.0]], false), s.accent, w, [0.0, 0.0], 80);
        let mut y = top + lh;
        let mut i = 0;
        while y < y1 - b.pad * 0.5 {
            p.line(&polyline(&[[x0 + b.pad * 0.5, y], [x1 - b.pad * 0.5, y]], false), s.fill2, w * 0.7, [0.0, 0.0], 81 + i);
            y += lh;
            i += 1;
        }
    }
}
