//! 贴在纸上的冲印照片（design/editor.md「插入图片」怎么画）：近白的相纸、一圈白边、两层贴着的影，按笔记和块序号微歪；
//! 宽 = 版心 × share，竖图按高不超过窗口高 × max_h 收。照片下一行小字是说明（Markdown 的 alt）。
//! 图位先铺纸的桌面色 fill2：图在后台解码（kb-render images.rs），解好之前、文件不在时就是这一块；比例在 doc.rs 按文件头先定，解好时版面不跳。

use super::{Col, doc::Photo, faded, fill, text};
use crate::{draw::Prim, painter::Painter, sheet};

/// 从 y 起贴一张照片，返回高度（含说明）。i 是块的下标：和笔记的种子一起定歪几度。
pub fn paint(p: &mut Painter, c: &Col, ph: &Photo, alt: &str, y: f32, i: usize) -> f32 {
    let (pr, d) = (c.print, c.d);
    let mut w = c.w * pr.share;
    let mut h = w / ph.aspect;
    let cap = c.screen_h * pr.max_h;
    if h > cap {
        (h, w) = (cap, cap * ph.aspect);
    }
    let b = pr.border * d;
    let outer = [c.x, y, c.x + w + b * 2.0, y + h + b * 2.0];
    let inner = [outer[0] + b, outer[1] + b, outer[2] - b, outer[3] - b];
    if !p.dry {
        let center = [(outer[0] + outer[2]) / 2.0, (outer[1] + outer[3]) / 2.0];
        p.out.push(Prim::Turn { center, angle: sheet::turn(c.seed.wrapping_add(i as u64), pr.tilt) });
        for sh in [&pr.shadow2, &pr.shadow] {
            sheet::under(p.out, outer, 0.0, sh, d, faded(sh.color, p.opacity));
        }
    }
    fill(p, outer, 0.0, pr.paper);
    fill(p, inner, 0.0, c.paper.fill2);
    if let Some(src) = &ph.src {
        p.image(inner, src);
    }
    if !p.dry {
        p.out.push(Prim::Unturn);
    }
    let mut total = outer[3] - y;
    if !alt.is_empty() {
        total += pr.caption_gap * d + text(p, alt, &c.t.small, c.x + pr.caption_x * d, outer[3] + pr.caption_gap * d, c.w);
    }
    total
}
