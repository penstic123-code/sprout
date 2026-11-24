//! 胶带：一条半透明的小矩形横跨上边中间。每种皮肤都带着它，颜色透明就是没有（样式字段 tape）。

use kb_theme::{FillMode, NodeStyle};

use super::{Decoration, Geo};
use crate::{painter::Painter, path};

pub struct Tape;

impl Decoration for Tape {
    fn over(&self, p: &mut Painter, b: &Geo, s: &NodeStyle) {
        if s.tape.color.0[3] <= 0.01 {
            return;
        }
        let (tw, th) = (s.tape.size[0] * b.k / 2.0, s.tape.size[1] * b.k / 2.0);
        let cx = (b.rect[0] + b.rect[2]) / 2.0;
        p.fill(&path::rect([cx - tw, b.rect[1] - th, cx + tw, b.rect[1] + th], 0.0), s.tape.color, FillMode::Solid, [0.0, 0.0]);
    }
}
