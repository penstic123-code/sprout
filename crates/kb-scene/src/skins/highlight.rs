//! 标题下的一笔马克笔：标题最后一行底下一道鲜亮的细线（accent = @line），压在字下面，略斜、两头不齐（手划过去的）。
//! 一张卡只有这一处鲜亮的颜色（visual-language.md「纸卡片」）。
//! 和 lab/sketch/draw.js 的 highlight 对应；画在写标题之前（slots.rs 的 title 调用 title_mark）。
//! 聊天里的粗体压的也是这一笔（kb-ui 的 chat_list 调 stroke）。

use kb_theme::{FillMode, NodeStyle, Rgba};

use super::{Decoration, Geo};
use crate::{
    draw::Rect,
    noise::hash32,
    painter::Painter,
    path::polyline,
    slots::shown,
};

pub struct Highlight;

impl Decoration for Highlight {
    fn title_mark(&self, p: &mut Painter, b: &Geo, s: &NodeStyle, line: Rect) {
        // 点和标签级（正文不显示）只有一行字，不加荧光笔。
        if s.accent.0[3] <= 0.01 || !shown(&s.body) {
            return;
        }
        let band = p.pencil.underline;
        stroke(p, line, s.accent, b.k, band);
    }
}

/// 在一行字（line 是这行字的矩形）上划一笔 color，band 是起点和高度（行高的比例，主题 [pencil] underline / marker）；k 是一个尺寸单位的像素数。
pub fn stroke(p: &mut Painter, line: Rect, color: Rgba, k: f32, band: [f32; 2]) {
    let lh = line[3] - line[1];
    let (x, y, w, h) = (line[0], line[1] + lh * band[0], line[2] - line[0], lh * band[1]);
    // 每张卡一个固定的歪法：种子取元素 id，缩放拖动时不闪。
    let skew = (hash32(p.seed as u32) % 7) as f32 * 0.2;
    let pts = [[x - 3.0 * k, y + (2.0 + skew) * k], [x + w + 4.0 * k, y - k], [x + w + 2.0 * k, y + h - k], [x - 2.0 * k, y + h + k]];
    p.fill(&polyline(&pts, true), color, FillMode::Solid, [0.0, 0.0]);
}
