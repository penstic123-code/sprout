//! 标题装饰的几何（荧光笔、下划线、页签，主题 [heading.*]）：卡片标题（slots.rs、node.rs）和浮条的选项胶囊（kb-ui capsule.rs）
//! 共用这一份，"标题装饰长什么样"只有一条规则。纯几何，不碰排版库：行有多宽、行框在哪由调用方量好给进来。

use kb_theme::{HeadingStyle, Rgba};

use crate::draw::{Color, Prim, Rect};

fn fade(c: Rgba, opacity: f32) -> Color {
    let [r, g, b, a] = c.0;
    [r, g, b, a * opacity]
}

/// 一行字下面的荧光笔和下划线，一行一份（荧光笔像 CSS 的 box-decoration-break: clone）：荧光笔从行框的 band[0] 到 band[1]、
/// 左右各伸出 pad；下划线在行框的 band[0] 处、宽 line。x、w 是字的左端和宽，top、lh 是行框顶和高，k 是一个尺寸单位的像素数，
/// opacity 乘在色的透明度上。
pub fn line_marks(out: &mut Vec<Prim>, h: &HeadingStyle, [x, w]: [f32; 2], [top, lh]: [f32; 2], k: f32, opacity: f32) {
    if h.mark.0[3] > 0.0 {
        let pad = h.pad * k;
        out.push(Prim::Fill { rect: [x - pad, top + lh * h.band[0], x + w + pad, top + lh * h.band[1]], radius: pad / 2.0, corner: 1.0, color: fade(h.mark, opacity) });
    }
    if h.line > 0.0 {
        let y = top + lh * h.band[0];
        out.push(Prim::Fill { rect: [x, y, x + w, y + h.line * k], radius: 0.0, corner: 1.0, color: fade(h.color, opacity) });
    }
}

/// 标题页签：卡顶探出一枚区域色签，离卡左边 tab_x；签的下半截压在纸下（调用方先画签再画纸），只露出 tab[1] 高，顶上是圆的。
/// rect 是卡的矩形；没写大小（宽或高 0）不画。
pub fn tab(out: &mut Vec<Prim>, h: &HeadingStyle, rect: Rect, k: f32, opacity: f32) {
    let ([w, th], x) = (h.tab.map(|v| v * k), rect[0] + h.tab_x * k);
    if w > 0.0 && th > 0.0 {
        out.push(Prim::Fill { rect: [x, rect[1] - th, x + w, rect[1] + th], radius: th, corner: 1.0, color: fade(h.color, opacity) });
    }
}
