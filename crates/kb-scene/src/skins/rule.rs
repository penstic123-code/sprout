//! 粗墨横线的两段短横（visual-language.md「纸卡片」）；整道横线是内容槽 rule（slots.rs），这里只有不占整行的两种：
//!   Stub  左下角一小段墨（问题卡），长 band、粗 rule.width，左端压在内边距线上；内容区往上让出它。
//!   Tick  标题这一行右端一小段红（封面，accent），长 band、粗 rule.width，和这一行的中线对齐。
//! 都只在卡片级（正文显示时）画。

use kb_theme::{FillMode, NodeStyle};

use super::{Decoration, Geo, Info};
use crate::{
    draw::Rect,
    painter::Painter,
    path,
    slots::{self, shown},
};

pub struct Stub;
pub struct Tick;

impl Decoration for Stub {
    fn area(&self, a: Rect, b: &Geo, s: &NodeStyle, _: &Info) -> Rect {
        if shown(&s.body) && b.band >= 1.0 { [a[0], a[1], a[2], a[3] - s.rule.width * b.k - slots::gap(b.pad)] } else { a }
    }
    fn over(&self, p: &mut Painter, b: &Geo, s: &NodeStyle, _: &Info) {
        if !shown(&s.body) || b.band < 1.0 {
            return;
        }
        let (x, y) = (b.rect[0] + b.pad, b.rect[3] - b.pad);
        p.fill(&path::rect([x, y - s.rule.width * b.k, x + b.band, y], 0.0), s.rule.color, FillMode::Solid);
    }
}

impl Decoration for Tick {
    fn title_mark(&self, p: &mut Painter, b: &Geo, s: &NodeStyle, _: &Info, line: Rect, room: [f32; 2]) {
        if !shown(&s.body) || b.band < 1.0 {
            return;
        }
        let (mid, h) = ((line[1] + line[3]) / 2.0, s.rule.width * b.k / 2.0);
        p.fill(&path::rect([room[1] - b.band, mid - h, room[1], mid + h], 0.0), s.accent, FillMode::Solid);
    }
}
