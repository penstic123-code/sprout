//! 问题卡的问号（visual-language.md「纸卡片」）：一笔粗墨问号占右边一栏，是这张卡的画——画的线（[pencil.brush]，有笔压），
//! 路径在主题 [doodle.question]（ink 层是那一笔，tint 层是问号的点，填 accent：这张卡唯一的红）。
//! 图标的方框边长 = 纸高减上下内边距，右上角压在内边距线上；路径只占方框右边那一截，所以问号多宽由路径决定，
//! 内容区（标题、正文）让出问号最左边再空一个槽间距。笔宽是粗墨横线的两倍：问号和横线同一种墨，问号是画，更重。
//! 只在卡片级（正文显示时）画；远看的标签级只有标题。

use kb_theme::{Doodle, NodeStyle, Rgba, doodle::GRID};

use super::{Decoration, Geo, Info};
use crate::{draw::Rect, painter::Painter, slots::{self, shown}};

pub struct Qmark;

const NAME: &str = "question";

/// 问号的方框：左上角、边长（屏幕像素）。
fn frame(b: &Geo) -> ([f32; 2], f32) {
    let size = b.rect[3] - b.rect[1] - b.pad * 2.0;
    ([b.rect[2] - b.pad - size, b.rect[1] + b.pad], size)
}

/// 路径最左边在网格里的横坐标（墨线和点一起算）。
fn left(d: &Doodle) -> f32 {
    d.ink.iter().chain(&d.tint).flat_map(|s| s.pts.iter().map(|p| p[0])).fold(GRID, f32::min)
}

impl Decoration for Qmark {
    fn area(&self, a: Rect, b: &Geo, s: &NodeStyle, i: &Info) -> Rect {
        let Some(d) = i.doodles.get(NAME).filter(|_| shown(&s.body)) else { return a };
        let (at, size) = frame(b);
        [a[0], a[1], a[2].min(at[0] + left(d) * size / GRID - slots::gap(b.pad) + b.pad), a[3]]
    }
    fn over(&self, p: &mut Painter, b: &Geo, s: &NodeStyle, _: &Info) {
        if !shown(&s.body) {
            return;
        }
        let (at, size) = frame(b);
        let width = s.rule.width * 2.0 * b.k;
        p.doodle(NAME, at, size, s.rule.color, Rgba([0.0; 4]), Some(s.accent), width);
    }
}
