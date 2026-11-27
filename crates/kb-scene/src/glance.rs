//! 远看时的一张卡（restyle-v3.md 2.8，ui-redesign.md「远看规矩」细节档）：中间档、地图档不走皮肤，
//! 只画这张卡在卡片级的那张纸（sheet.rs，远近同一张纸），纸上留一样认路的东西：
//! 照片卡（皮肤 far_image）是满版照片；别的卡是"白卡 + 色条"（主人 2026-11-26）：卡顶一道所在框的区域色条，
//! 下面一个居中的加粗标题，小到读不出（[lod] read）就不写，只剩纸和色条。
//! 标题按屏上字号排（至少 [lod] title_px，整句放得进就放大到封顶 title_max；取整后进排版缓存的键，缩放时不每帧重排），最多两行、放不下省略号；
//! 折好的行按实例留着（`Titles`），字号和宽没变就不再折，远看平移时一屏几千张卡不每帧折行、分配；
//! 字多的卡不缩小字、不留白（主人：字多的卡不能空白）。只画，不判断哪一档（board.rs 定）。

use std::{collections::HashMap, sync::Arc};

use kb_domain::Id;
use kb_theme::{NodeStyle, Rgba, theme::LodRule};

use crate::{
    draw::{Align, Prim, Rect},
    measure,
    painter::Painter,
    sheet,
};

/// 远看标题折好的行，每个实例一份，键是（屏上字号、可写的宽）。宽丢掉 f32 尾数的低 10 位再当键（相对差约 1/8000）：
/// 平移时纸的屏上宽度只差浮点误差，按原值当键几乎每帧都不中；归档的差远小于估宽本身的误差，折出来的行一样。
/// 另记整句放得进的字号和可写宽之比（`fit`）：折行只看 宽 / 字号，这个比和缩放无关，每张卡只算一次，缩放时不每帧重找。
/// 标题的字来自后台缓存、字号规则来自主题：白板和样式缓存同一把钥匙清（board/cards.rs）。
#[derive(Default)]
pub struct Titles(HashMap<Id, Title>);

struct Title {
    fit: f32,
    key: (u32, u32),
    rows: Vec<String>,
}

/// 量整句放得进的字号：可写区宽 1000、高 1000 × aspect 时，最多 lines 行、行高 lh、不截字的最大整数字号，除以 1000。
const REF: u32 = 1000;
fn fit(text: &str, tr: f32, lines: usize, lh: f32, aspect: f32) -> f32 {
    let ok = |px: u32| {
        let rows = measure::wrap(text, px as f32, tr, REF as f32, lines + 1);
        rows.len() <= lines && rows.len() as f32 * px as f32 * lh <= REF as f32 * aspect
    };
    let (mut lo, mut hi) = (0, REF);
    while lo < hi {
        let mid = (lo + hi).div_ceil(2);
        if mid > 0 && ok(mid) { lo = mid } else { hi = mid - 1 }
    }
    lo as f32 / REF as f32
}

impl Titles {
    pub fn clear(&mut self) {
        self.0.clear();
    }

    fn get(&mut self, id: Id, text: &str, tr: f32, lines: usize, lh: f32, aspect: f32) -> &mut Title {
        self.0.entry(id).or_insert_with(|| Title { fit: fit(text, tr, lines, lh, aspect), key: (0, 0), rows: Vec::new() })
    }
}

impl Title {
    fn wrap(&mut self, text: &str, px: f32, tr: f32, room: f32, rows: usize) -> &[String] {
        let key = (px as u32, room.to_bits() >> 10);
        if self.key != key || self.rows.is_empty() {
            (self.key, self.rows) = (key, measure::balanced(text, px, tr, room, rows));
        }
        &self.rows
    }
}

/// rect 是纸在屏上的矩形（物理像素）；p.k 是纸的尺寸单位（影、圆角跟着它），p.dpr 是系统缩放。
/// image：照片卡的图（满版铺进纸的圆角里）；strip：卡顶色条的颜色（所在框的区域色，没有是 None）；title：标题和它的实例（读得出才写）。
#[allow(clippy::too_many_arguments)]
pub fn paint(p: &mut Painter, rect: Rect, paper: &NodeStyle, image: Option<&Arc<str>>, strip: Option<Rgba>, title: Option<(Id, &str)>, lod: &LodRule, titles: &mut Titles) {
    sheet::paint(p, rect, paper, paper.fill);
    let r = sheet::radius(paper, p.k, rect);
    let c = sheet::corner(paper.corner, r, rect, p.corner_min);
    if let Some(src) = image {
        sheet::photo(p.out, rect, [r, c], src, p.opacity);
        return;
    }
    // 卡顶色条：裁进纸的圆角里，标题在色条下面那截居中。
    let band = strip.map_or(0.0, |_| (rect[3] - rect[1]) * lod.strip);
    if let Some(color) = strip {
        p.out.push(Prim::Clip { rect, radius: r, corner: c });
        p.out.push(Prim::Fill { rect: [rect[0], rect[1], rect[2], rect[1] + band], radius: 0.0, corner: 1.0, color: color.alpha(p.opacity) });
        p.out.push(Prim::Unclip);
    }
    let Some((id, title)) = title.filter(|(_, t)| !t.is_empty()) else { return };
    // 屏上字号（逻辑像素）：至少按 title_px、小卡上收到放得进（lod.rs `title_room`，按整张纸量，和框收不收成一块同一个数；
    // 字多的省略号收尾，不缩小）；整句放得进更大的字号就取它，封顶 title_max。小于 read 就不写。取整：排版缓存按字号分。
    // title_room 只用纸高的 title_room[1]，色条落在留出的那截里；字在色条下面那截居中。
    let area = [rect[0], rect[1] + band, rect[2], rect[3]];
    let t = &paper.title;
    let lines = t.max_lines.max(1.0) as usize;
    let (w, h) = ((rect[2] - rect[0]) / p.dpr, (rect[3] - rect[1]) / p.dpr);
    let [rw, rh] = lod.title_room;
    let base = lod.title_px.min(crate::lod::title_room([w, h], t, lod)).round();
    let e = titles.get(id, title, t.tracking, lines, t.line_height, (h * rh) / (w * rw));
    let px = base.max((e.fit * w * rw).floor().min(lod.title_max));
    if px < lod.read {
        return;
    }
    let ts = kb_theme::TextStyle { size: px, weight: lod.title_weight, ..t.clone() };
    let rows = e.wrap(title, px, t.tracking, w * rw, lines);
    // 每行各自居中，一行一段字、不给宽度上限：宽度随缩放差一点浮点误差就会让渲染器的排版缓存每帧不中。
    p.k = p.dpr;
    let lh = px * t.line_height * p.dpr;
    let (cx, top) = ((area[0] + area[2]) / 2.0, (area[1] + area[3]) / 2.0 - lh * rows.len() as f32 / 2.0);
    for (i, row) in rows.iter().enumerate() {
        let rw = measure::width(row, px, t.tracking) * p.dpr;
        p.text(row, &ts, cx - rw / 2.0, top + lh * i as f32, f32::INFINITY, Align::Start, 1.0);
    }
}
