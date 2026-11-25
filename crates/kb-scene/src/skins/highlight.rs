//! 荧光笔：标题最后一行下半截的一笔淡彩（fill2 = @mid），压在字下面，略斜、两头不齐（手划过去的）。
//! 和 lab/sketch/draw.js 的 highlight 对应；画在写标题之前（slots.rs 的 title 调用 title_mark）。

use kb_theme::{FillMode, NodeStyle};

use super::{Decoration, Geo};
use crate::{
    draw::Rect,
    noise::hash32,
    painter::Painter,
    path::polyline,
    slots::shown,
};

pub struct Highlight;

/// 一笔从行高的这个位置起、这么高（行高的比例）。
const TOP: f32 = 0.48;
const HEIGHT: f32 = 0.38;

impl Decoration for Highlight {
    fn title_mark(&self, p: &mut Painter, b: &Geo, s: &NodeStyle, line: Rect) {
        // 点和标签级（正文不显示）只有一行字，不加荧光笔。
        if s.fill2.0[3] <= 0.01 || !shown(&s.body) {
            return;
        }
        let k = b.k;
        let lh = line[3] - line[1];
        let (x, y, w, h) = (line[0], line[1] + lh * TOP, line[2] - line[0], lh * HEIGHT);
        // 每张卡一个固定的歪法：种子取元素 id，缩放拖动时不闪。
        let skew = (hash32(p.seed as u32) % 7) as f32 * 0.2;
        let pts = [[x - 3.0 * k, y + (2.0 + skew) * k], [x + w + 4.0 * k, y - k], [x + w + 2.0 * k, y + h - k], [x - 2.0 * k, y + h + k]];
        p.fill(&polyline(&pts, true), s.fill2, FillMode::Solid, [0.0, 0.0]);
    }
}
