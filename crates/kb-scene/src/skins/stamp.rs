//! 日期章：卡片里写着日期时，右下角盖一枚歪着的圆章，章里是"月·日"（content.rs 认出来的）。
//! 形状、颜色、浓淡、歪几度、字样式在主题 [journal] stamp（字样式加载时就算好，这里不再查字体表）。
//! 盖在字下面（inside 钩子），像真的印在纸上。只在卡片级（正文显示时）出现。和 lab/sketch/draw.js 的 stamp 对应。

use kb_theme::{NodeStyle, Rgba};

use super::{Decoration, Geo, Info, doodle_width};
use crate::{
    draw::{Align, Prim},
    painter::Painter,
    slots::shown,
};

pub struct Stamp;

impl Decoration for Stamp {
    fn inside(&self, p: &mut Painter, b: &Geo, s: &NodeStyle, info: &Info) {
        let c = &info.journal.stamp;
        if info.content.date.is_empty() || c.doodle.0.is_empty() || !shown(&s.body) || p.dry {
            return;
        }
        let k = b.k;
        let size = c.size * k;
        let [cx, cy] = [b.rect[2] - b.pad - size / 2.0, b.rect[3] - b.pad - size / 2.0];
        let [r, g, bl, a] = c.color.0;
        // 歪着盖：包进一对 Turn/Unturn，渲染时整枚章（圈和字）一次转好。
        p.out.push(Prim::Turn { center: [cx, cy], angle: c.tilt.to_radians() });
        p.doodle(c.doodle.0, [cx - size / 2.0, cy - size / 2.0], size, Rgba([r, g, bl, a * c.opacity]), Rgba([0.0; 4]), None, doodle_width(p.pencil, c.size) * k);
        p.text(&info.content.date, &c.text, cx, cy - c.text.size * k / 2.0, size, Align::Center, 1.0);
        p.out.push(Prim::Unturn);
    }
}
