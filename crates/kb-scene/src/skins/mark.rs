//! 功能记号（[skin.*] mark，kb_theme::Mark）：纸角上一枚贴纸，中间档满屏的卡里一眼认出是问题、想法还是来源。
//! 贴纸的形状和颜色是主题 [deco.*] 的配方，画法和手绘贴纸同一个（ink/paint.rs `sticker`）；这里只管摆在纸的哪。

use kb_theme::Mark;

use super::Geo;
use crate::{ink::paint, painter::Painter};

/// 贴纸框（宽 size、高 size × aspect，纸的尺寸单位）的右上角离纸的右上角 at（往左、往下）。b.rect 是纸。
pub fn paint(p: &mut Painter, b: &Geo, m: &Mark) {
    let Some(d) = p.theme.deco.get(&m.deco) else { return };
    let k = b.k;
    let (right, top) = (b.rect[2] - m.at[0] * k, b.rect[1] + m.at[1] * k);
    // 单位框的 y 从 -0.5 到 0.5（乘 aspect）：横轴在框的半高处。
    let y = top + m.size * d.aspect * k / 2.0;
    let ends = [[right - m.size * k, y], [right, y]];
    paint::sticker(p.out, d, p.theme, None, ends, k, p.dpr, p.seed, p.opacity);
}
