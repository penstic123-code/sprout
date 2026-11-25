//! 闪光：封面插画旁的三颗四角星（一大一小一对，再单独一颗）。形状是主题 [doodle.sparkle]，和插画同一支笔。
//! 只在卡片级（正文显示时）出现：标签和点那么小，三颗星会挤成一团糊在选中圈上。
//! 位置按封面图的区域排（图高是卡宽的 0.62，slots.rs 的 image 槽同一条规则）。

use kb_theme::NodeStyle;

use super::{Decoration, Geo, Info};
use crate::{painter::Painter, slots::shown};

pub struct Sparkle;

const NAME: &str = "sparkle";
/// 封面图高 / 卡宽（同 slots.rs 的 image 槽）。
const IMAGE: f32 = 0.62;

impl Decoration for Sparkle {
    fn over(&self, p: &mut Painter, b: &Geo, s: &NodeStyle, _: &Info) {
        if !shown(&s.body) {
            return;
        }
        let [x0, y0, ..] = b.rect;
        let (w, ih, k) = (b.rect[2] - x0, (b.rect[2] - x0) * IMAGE, b.k);
        let star = |p: &mut Painter, x: f32, y: f32, size: f32| {
            let w = super::doodle_width(p.pencil, size / p.k) * p.k;
            p.doodle(NAME, [x, y], size, s.stroke.color, s.fill, None, w);
        };
        let big = 14.0 * k;
        star(p, x0 + w * 0.12, y0 + ih * 0.2, big);
        star(p, x0 + w * 0.12 + big * 1.2, y0 + ih * 0.2 + big * 0.95, (big * 0.62).max(10.0 * k));
        star(p, x0 + w * 0.8, y0 + ih * 0.42, 12.0 * k);
    }
}
