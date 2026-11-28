//! 页上的照片（design/editor.md「插入图片」、restyle-v3.md 2.4 满版照片）：图比版心左右各宽出 bleed，
//! 裁成圆角（sheet::photo），竖图按高不超过窗口高 × max_h 收窄、居中。照片下一行小字是说明（Markdown 的 alt）。
//! 图位先铺纸的桌面色 fill2：图在后台解码（kb-render images.rs），解好之前、文件读不到时这一块正中画淡墨的图片线图（同白板上的照片卡，slots.rs `placeholder`）；比例在 doc.rs 按文件头先定，解好时版面不跳。

use kb_domain::media::Media;

use super::{Col, doc::Photo, fill, frame, line, text};
use crate::{draw::{Prim, Rect}, painter::Painter, sheet};

/// 悬停在图片/音视频块上时右上角画圆形删除钮（×），并把热区记进 c.photo_del。
fn del_button(p: &mut Painter, c: &Col, rect: Rect) {
    if p.dry {
        return;
    }
    let d = c.d;
    let h = rect[3] - rect[1];
    let sz = (c.r.check_box * d * 2.0).min(h);
    let gap = (c.r.todo_gap * d).min((h - sz) / 2.0).max(0.0);
    let btn = [rect[2] - gap - sz, rect[1] + gap, rect[2] - gap, rect[1] + gap + sz];
    c.photo_del.set(Some(btn));
    let hovered = c.pointer.is_some_and(|pt| pt[0] >= rect[0] && pt[0] <= rect[2] && pt[1] >= rect[1] && pt[1] <= rect[3]);
    if !hovered {
        return;
    }
    fill(p, btn, sz / 2.0, c.paper.rule.color);
    let q = sz / 2.0 / 2.0;
    let [x0, y0, x1, y1] = [btn[0] + q, btn[1] + q, btn[2] - q, btn[3] - q];
    let w = c.r.check_width * d;
    line(p, vec![[x0, y0], [x1, y1]], c.paper.fill, w);
    line(p, vec![[x1, y0], [x0, y1]], c.paper.fill, w);
}

/// 从 y 起放一张照片或音视频附件块，返回高度（含说明）。
pub fn paint(p: &mut Painter, c: &Col, ph: &Photo, alt: &str, y: f32) -> f32 {
    if let Some(kind @ (Media::Audio | Media::Video)) = ph.media {
        let d = c.d;
        let [px, py] = c.r.code_pad.map(|v| v * d);
        let tag = if kind == Media::Audio { "音频" } else { "视频" };
        let label = if alt.is_empty() { format!("{tag} · {}", ph.name) } else { format!("{tag} · {alt} ({})", ph.name) };
        let dry = std::mem::replace(&mut p.dry, true);
        let th = text(p, &label, &c.t.body, c.x + px, y + py, (c.w - px * 2.0).max(d));
        p.dry = dry;
        let rect = [c.x, y, c.x + c.w, y + th + py * 2.0];
        let r = (c.print.radius * d).min((rect[3] - rect[1]) / 2.0);
        if !p.dry {
            p.out.push(Prim::Fill { rect, radius: r, corner: sheet::corner(c.paper.corner, r, rect, p.corner_min), color: c.paper.fill2.alpha(p.opacity) });
        }
        frame(p, rect, c.paper.edge.color, c.paper.edge.width * d);
        text(p, &label, &c.t.body, c.x + px, y + py, (c.w - px * 2.0).max(d));
        del_button(p, c, rect);
        return th + py * 2.0;
    }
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
    del_button(p, c, rect);
    let mut total = h;
    if !alt.is_empty() {
        total += pr.caption_gap * d + text(p, alt, &c.t.small, c.x + pr.caption_x * d, rect[3] + pr.caption_gap * d, c.w);
    }
    total
}
