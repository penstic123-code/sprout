//! 想法卡标题下的一笔：红色（accent）、有笔压的画的线（[pencil.brush]），长度是标题这一行字宽的 0.6，
//! 略斜、从左边起笔。一张卡唯一的一处红（visual-language.md「纸卡片」）。只在卡片级（正文显示时）画。

use kb_theme::NodeStyle;

use super::{Decoration, Geo};
use crate::{draw::Rect, painter::Painter, path::polyline, slots::shown};

pub struct Brushline;

impl Decoration for Brushline {
    fn title_mark(&self, p: &mut Painter, _: &Geo, s: &NodeStyle, line: Rect, _room: [f32; 2]) {
        if !shown(&s.body) {
            return;
        }
        let lh = line[3] - line[1];
        let (x, y, w) = (line[0], line[3] + lh * 0.12, (line[2] - line[0]) * 0.6);
        let width = p.pencil.doodle_width * p.k;
        p.brush(&polyline(&[[x, y + lh * 0.04], [x + w, y - lh * 0.03]], false), s.accent, width, 90);
    }
}
