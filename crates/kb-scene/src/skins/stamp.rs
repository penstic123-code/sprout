//! 日期章：卡片里写着日期时，右下角盖一枚歪着的圆章，章里是"月·日"（content.rs 认出来的）。
//! 形状、颜色、浓淡、歪几度、字体在主题 [journal] stamp。盖在字下面（inside 钩子），像真的印在纸上。
//! 只在卡片级（正文显示时）出现。和 lab/sketch/draw.js 的 stamp 对应。

use kb_theme::{Font, NodeStyle, Rgba, TextStyle};

use super::{Decoration, Geo, Info, doodle_width};
use crate::{draw::Align, painter::Painter, slots::shown};

pub struct Stamp;

impl Decoration for Stamp {
    fn inside(&self, p: &mut Painter, b: &Geo, s: &NodeStyle, info: &Info) {
        let c = &info.journal.stamp;
        if info.content.date.is_empty() || c.doodle.is_empty() || !shown(&s.body) {
            return;
        }
        let k = b.k;
        let size = c.size * k;
        let [cx, cy] = [b.rect[2] - b.pad - size / 2.0, b.rect[3] - b.pad - size / 2.0];
        let [r, g, bl, a] = c.color.0;
        let color = Rgba([r, g, bl, a * c.opacity]);
        let start = p.out.len();
        p.doodle(&c.doodle, [cx - size / 2.0, cy - size / 2.0], size, color, Rgba([0.0; 4]), None, doodle_width(p.pencil, c.size) * k);
        let t = TextStyle { size: c.size * c.text, weight: 400.0, color, opacity: 1.0, line_height: 1.0, max_lines: 1.0, font: Font::intern(&c.font) };
        p.text(&info.content.date, &t, cx, cy - t.size * k / 2.0, size, Align::Center, 1.0);
        if !p.dry {
            crate::turn::rotate(&mut p.out[start..], [cx, cy], c.tilt.to_radians(), p.dpr);
        }
    }
}
