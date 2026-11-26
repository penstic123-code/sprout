//! 远看时的一张卡（restyle-v3.md 2.8，ui-redesign.md「远看规矩」细节档）：中间档、地图档不走皮肤，
//! 只画这张卡在卡片级的那张纸（sheet.rs，远近同一张纸），纸上留一样认路的东西：
//! 照片卡（皮肤 far_image）是满版照片；别的卡中间档写一个居中的标题，地图档什么都不写（地图档认路靠区域一叠，cover.rs）。
//! 标题按屏上字号排（[lod] title_px，取整后进排版缓存的键，缩放时不每帧重排），最多两行、放不下省略号；
//! 字多的卡不缩小字、不留白（主人：字多的卡不能空白）。只画，不判断哪一档（board.rs 定）。

use std::sync::Arc;

use kb_theme::{NodeStyle, theme::LodRule};

use crate::{
    draw::{Align, Rect},
    measure,
    painter::Painter,
    sheet,
};

/// rect 是纸在屏上的矩形（物理像素）；p.k 是纸的尺寸单位（影、圆角跟着它），p.dpr 是系统缩放。
/// image：照片卡的图（满版铺进纸的圆角里）；title：中间档的标题（地图档给 None）。
pub fn paint(p: &mut Painter, rect: Rect, paper: &NodeStyle, image: Option<&Arc<str>>, title: Option<&str>, lod: &LodRule) {
    sheet::paint(p, rect, paper, paper.fill);
    if let Some(src) = image {
        let r = sheet::radius(paper, p.k, rect);
        let c = sheet::corner(paper.corner, r, rect, p.corner_min);
        sheet::photo(p.out, rect, [r, c], src, p.opacity);
        return;
    }
    let Some(title) = title.filter(|t| !t.is_empty()) else { return };
    // 屏上字号（逻辑像素）：title_px，小卡上收到一行写得下 title_chars 个字、标题的几行（卡片标题的 max_lines，样张两行）
    // 放得进卡高的 title_room[1]。取整：排版缓存按字号分。
    let t = &paper.title;
    let rows = t.max_lines.max(1.0);
    let (w, h) = ((rect[2] - rect[0]) / p.dpr, (rect[3] - rect[1]) / p.dpr);
    let [rw, rh] = lod.title_room;
    let px = lod.title_px.min(w * rw / lod.title_chars).min(h * rh / (rows * t.line_height)).round();
    if px < 1.0 {
        return;
    }
    let ts = kb_theme::TextStyle { size: px, ..t.clone() };
    let rows = measure::wrap(title, px, t.tracking, w * rw, rows as usize);
    // 每行各自居中，一行一段字、不给宽度上限：宽度随缩放差一点浮点误差就会让渲染器的排版缓存每帧不中。
    p.k = p.dpr;
    let lh = px * t.line_height * p.dpr;
    let (cx, top) = ((rect[0] + rect[2]) / 2.0, (rect[1] + rect[3]) / 2.0 - lh * rows.len() as f32 / 2.0);
    for (i, row) in rows.iter().enumerate() {
        let rw = measure::width(row, px, t.tracking) * p.dpr;
        p.text(row, &ts, cx - rw / 2.0, top + lh * i as f32, f32::INFINITY, Align::Start, 1.0);
    }
}
