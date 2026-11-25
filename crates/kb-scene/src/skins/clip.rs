//! 回形针：卡片正文带链接时，上边别一枚（"别着一份资料"）。形状是主题 [doodle.<journal.clip.doodle>]，
//! 位置、大小、露出多少在 [journal] clip。只在卡片级（正文显示时）出现。和 lab/sketch/editor.js 的回形针对应。
//! 画在 over 钩子：针是别在纸外面的东西，要压在纸上面。

use kb_theme::NodeStyle;

use super::{Decoration, Geo, Info};
use crate::{doodle::width as doodle_width, painter::Painter, slots::shown};

pub struct Clip;

impl Decoration for Clip {
    fn over(&self, p: &mut Painter, b: &Geo, s: &NodeStyle, info: &Info) {
        let c = &info.journal.clip;
        if !info.content.link || c.doodle.0.is_empty() || !shown(&s.body) {
            return;
        }
        let size = c.size * b.k;
        let x = b.rect[0] + (b.rect[2] - b.rect[0]) * c.at - size / 2.0;
        let y = b.rect[1] - size * c.rise;
        p.doodle(c.doodle.0, [x, y], size, c.color, s.fill, None, doodle_width(p.pencil, c.size) * b.k);
    }
}
