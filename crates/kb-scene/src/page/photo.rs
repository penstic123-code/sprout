//! 页上的照片（design/editor.md「插入图片」、restyle-v3.md 2.4 满版照片）：图比版心左右各宽出 bleed，
//! 裁成圆角（sheet::photo），竖图按高不超过窗口高 × max_h 收窄、居中。照片下一行小字是说明（Markdown 的 alt）。
//! 图位先铺纸的桌面色 fill2：图在后台解码（kb-render images.rs），解好之前、文件读不到时这一块正中画淡墨的图片线图（同白板上的照片卡，slots.rs `placeholder`）；比例在 doc.rs 按文件头先定，解好时版面不跳。

use super::{Col, doc::Photo, text};
use crate::{draw::Prim, painter::Painter, sheet};

/// 从 y 起放一张照片，返回高度（含说明）。
pub fn paint(p: &mut Painter, c: &Col, ph: &Photo, alt: &str, y: f32) -> f32 {
    let (pr, d) = (c.print, c.d);
    let bleed = pr.bleed * d;
    let mut w = c.w + bleed * 2.0;
    let mut h = w / ph.aspect;
    let cap = c.screen_h * pr.max_h;
    if h > cap {
        (h, w) = (cap, cap * ph.aspect);
    }
    let x = c.x + c.w / 2.0 - w / 2.0;
    let rect = [x, y, x + w, y + h];
    let r = (pr.radius * d).min(w / 2.0).min(h / 2.0);
    // 图位的底和照片同一个角形（纸的 corner）。
    let shape = [r, sheet::corner(c.paper.corner, r, rect, p.corner_min)];
    if !p.dry {
        p.out.push(Prim::Fill { rect, radius: r, corner: shape[1], color: c.paper.fill2.alpha(p.opacity) });
    }
    if p.dry {
    } else if ph.missing {
        crate::slots::placeholder(p, rect);
    } else if let Some(src) = ph.src.as_ref() {
        sheet::photo(p.out, rect, shape, src, p.opacity);
    }
    let mut total = h;
    if !alt.is_empty() {
        total += pr.caption_gap * d + text(p, alt, &c.t.small, c.x + pr.caption_x * d, rect[3] + pr.caption_gap * d, c.w);
    }
    total
}
