//! 右上角的线描小图标（样式 doodle 名、doodle_size 大小，形状查主题 [doodle.*]）：功能决定画什么（[kind.*] doodle）。
//! 里面的淡彩是卡片的 fill2（@mid），形状里的白纸是卡片底色；墨线和边框同一支笔。标题让出它占的宽度（slots.rs）。

use kb_theme::NodeStyle;

use super::{Decoration, Geo};
use crate::{painter::Painter, slots::shown};

pub struct Doodle;

/// 小图标的线宽：随图大小变（参考图里大插画的线更粗），尺寸单位。
pub fn width(size: f32) -> f32 {
    1.2 + size * 0.015
}

impl Decoration for Doodle {
    fn over(&self, p: &mut Painter, b: &Geo, s: &NodeStyle) {
        // 点和标签级（正文不显示）没有地方放小图标。
        if s.doodle.0.is_empty() || s.doodle_size <= 0.0 || !shown(&s.body) {
            return;
        }
        let k = b.k;
        let size = s.doodle_size * k;
        // 色带卡的图标在色带下面，其余在右上角内缘。
        let y = if b.band >= 1.0 { b.rect[1] + b.band + 8.0 * k } else { b.rect[1] + b.pad - 2.0 * k };
        let at = [b.rect[2] - b.pad - size + 4.0 * k, y];
        p.doodle(s.doodle.0, at, size, s.stroke.color, s.fill, Some(s.fill2), width(s.doodle_size) * k);
    }
}
