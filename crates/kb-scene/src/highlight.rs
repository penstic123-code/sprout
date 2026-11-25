//! 马克笔一笔：压在一行字下面的一道色块，略斜、两头不齐（手划过去的）。
//! 纸卡的标题不再划线（visual-language.md「纸卡片」）；现在只有聊天里的粗体用它（kb-ui 的 chat_list 调 stroke）。

use kb_theme::{FillMode, Rgba};

use crate::{draw::Rect, noise::hash32, painter::Painter, path::polyline};

/// 在一行字（line 是这行字的矩形）上划一笔 color，band 是起点和高度（行高的比例，主题 [pencil] marker）；k 是一个尺寸单位的像素数。
pub fn stroke(p: &mut Painter, line: Rect, color: Rgba, k: f32, band: [f32; 2]) {
    let lh = line[3] - line[1];
    let (x, y, w, h) = (line[0], line[1] + lh * band[0], line[2] - line[0], lh * band[1]);
    // 每张卡一个固定的歪法：种子取元素 id，缩放拖动时不闪。
    let skew = (hash32(p.seed as u32) % 7) as f32 * 0.2;
    let pts = [[x - 3.0 * k, y + (2.0 + skew) * k], [x + w + 4.0 * k, y - k], [x + w + 2.0 * k, y + h - k], [x - 2.0 * k, y + h + k]];
    p.fill(&polyline(&pts, true), color, FillMode::Solid, [0.0, 0.0]);
}
