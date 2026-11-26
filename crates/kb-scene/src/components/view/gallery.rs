//! 画廊画法（design/views.md、ui-redesign.md「主页规矩」最近）：按查询的排序一格一张小卡，从左到右、从上到下。
//! 格子最窄是主题 `[component.view_tile] size[0]`，放得下几列排几列、平分纸宽；高是 size[1]。
//! 卡正文里有库内图片（`Row::cover`）就在上面铺一块 band 高的图，下面写标题；没有图标题从顶上写、能多折几行。
//! 底下一行：左边区域色签（色条 + 白板名，行带 `chip` 才有），右边截止日期。放不下的最后一格写"还有 N 张"。只点开（`Hit::Card`），不收卡。

use kb_domain::view::{Row, Show};

use crate::{
    components::Hit,
    draw::{Align, Prim, Rect},
    measure,
    painter::Painter,
    sheet,
};

use super::{card, parts, Drawing, Vx};

pub struct Gallery;

struct Lay<'a> {
    tiles: Vec<(&'a Row, Rect)>,
    /// 放不下时最后一格：它的矩形、还剩几张。
    more: Option<(Rect, usize)>,
}

fn lay<'a>(vx: &Vx<'a>, ts: &kb_theme::NodeStyle) -> Lay<'a> {
    let (b, k) = (vx.body, vx.cx.k);
    let rows = &vx.feed.rows;
    let gap = vx.st.padding * k;
    let (min_w, h) = (ts.size[0] * k, ts.size[1] * k);
    let (full_w, full_h) = (b[2] - b[0], b[3] - b[1]);
    let cols = ((full_w + gap) / (min_w + gap)).floor().max(1.0) as usize;
    let lines = ((full_h + gap) / (h + gap)).floor().max(0.0) as usize;
    let w = (full_w - gap * (cols as f32 - 1.0)) / cols as f32;
    let room = cols * lines;
    let shown = if rows.len() <= room { rows.len() } else { room.saturating_sub(1) };
    let cell = |i: usize| {
        let (x, y) = (b[0] + (i % cols) as f32 * (w + gap), b[1] + (i / cols) as f32 * (h + gap));
        [x, y, x + w, y + h]
    };
    let tiles = rows[..shown].iter().enumerate().map(|(i, r)| (r, cell(i))).collect();
    Lay { tiles, more: (rows.len() > shown && room > 0).then(|| (cell(shown), rows.len() - shown)) }
}

impl Drawing for Gallery {
    fn show(&self) -> Show {
        Show::Gallery
    }

    fn build(&self, vx: &Vx, p: &mut Painter) {
        let k = p.k;
        let ts = vx.cx.theme.component_style(kb_domain::view::KIND, "tile");
        let l = lay(vx, &ts);
        let (dim, base) = (parts::dim(vx.cx.theme), p.opacity);
        let pad = ts.padding * k;
        let chip = vx.cx.theme.component_style(kb_domain::view::KIND, "chip");
        let mut looks = card::Looks::new(vx.cx.theme);
        let (title_h, tag_h) = (ts.title.size * ts.title.line_height * k, ts.tag.size * ts.tag.line_height * k);
        for &(row, r) in &l.tiles {
            p.opacity = if vx.feed.lit(row) { base } else { base * dim };
            sheet::paint(p, r, &ts, ts.fill);
            let mut y = r[1] + pad;
            if let Some(src) = &row.cover {
                // 图铺满卡的上面一截，裁进卡的圆角里（下沿是直的，图和字之间不另画线）。
                let radius = sheet::radius(&ts, k, r);
                let photo = [r[0], r[1], r[2], (r[1] + ts.band * k).min(r[3])];
                p.out.push(Prim::Fill { rect: photo, radius: 0.0, corner: 1.0, color: p.fade(ts.fill2) });
                p.out.push(Prim::Clip { rect: r, radius, corner: sheet::corner(ts.corner, radius, r, p.corner_min) });
                p.out.push(Prim::Image { rect: photo, src: src.clone(), alpha: p.opacity });
                p.out.push(Prim::Unclip);
                y = photo[3] + pad;
            }
            let stamp = row.props.iter().find(|(key, _)| key == "due").map(|(_, v)| parts::text_of(v));
            let bottom = r[3] - pad - if stamp.is_some() || row.chip.is_some() { tag_h } else { 0.0 };
            let lines = ((bottom - y) / title_h).floor().max(1.0);
            p.text(&row.title, &ts.title, r[0] + pad, y, r[2] - r[0] - pad * 2.0, Align::Start, lines);
            let foot = r[3] - pad - tag_h;
            let mut x = r[0] + pad;
            if let Some(c) = &row.chip {
                if let Some(color) = card::chip_solid(vx.cx.theme, &mut looks, c) {
                    let (cw, ch) = (chip.size[0] * k, chip.size[1] * k);
                    card::pill(p, [x, foot + (tag_h - ch) / 2.0, x + cw, foot + (tag_h + ch) / 2.0], chip.radius * k, color);
                    x += cw + pad / 2.0;
                }
                p.text(&c.title, &ts.tag, x, foot, (r[2] - pad - x).max(0.0), Align::Start, 1.0);
            }
            if let Some(d) = stamp {
                let w = measure::width(&d, ts.tag.size, ts.tag.tracking) * k;
                p.text(&d, &ts.tag, r[2] - pad - w, foot, w + pad, Align::Start, 1.0);
            }
        }
        p.opacity = base;
        if let Some((r, n)) = l.more {
            p.text(&parts::more(n), &vx.st.tag, r[0] + pad, r[1] + pad, r[2] - r[0], Align::Start, 1.0);
        }
    }

    fn hits(&self, vx: &Vx) -> Vec<(Rect, Hit)> {
        let ts = vx.cx.theme.component_style(kb_domain::view::KIND, "tile");
        lay(vx, &ts).tiles.into_iter().map(|(r, rect)| (rect, Hit::Card(r.id))).collect()
    }
}
