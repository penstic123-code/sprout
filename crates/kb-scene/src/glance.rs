//! 远看时的一张卡（restyle-v3.md 2.8，ui-redesign.md「远看规矩」细节档）：中间档、地图档不走皮肤，
//! 只画这张卡在卡片级的那张纸（sheet.rs，远近同一张纸），纸上留一样认路的东西：
//! 照片卡（皮肤 far_image）是满版照片；别的卡中间档写一个居中的标题，地图档什么都不写（地图档认路靠区域一叠，cover.rs）。
//! 标题按屏上字号排（[lod] title_px，取整后进排版缓存的键，缩放时不每帧重排），最多两行、放不下省略号；
//! 折好的行按实例留着（`Titles`），字号和宽没变就不再折，远看平移时一屏几千张卡不每帧折行、分配；
//! 字多的卡不缩小字、不留白（主人：字多的卡不能空白）。只画，不判断哪一档（board.rs 定）。

use std::{collections::HashMap, sync::Arc};

use kb_domain::Id;
use kb_theme::{NodeStyle, theme::LodRule};

use crate::{
    draw::{Align, Rect},
    measure,
    painter::Painter,
    sheet,
};

/// 中间档标题折好的行，每个实例一份，键是（屏上字号、可写的宽）。宽丢掉 f32 尾数的低 10 位再当键（相对差约 1/8000）：
/// 平移时纸的屏上宽度只差浮点误差，按原值当键几乎每帧都不中；归档的差远小于估宽本身的误差，折出来的行一样。
/// 标题的字来自后台缓存、字号规则来自主题：白板和样式缓存同一把钥匙清（board/cards.rs）。
#[derive(Default)]
pub struct Titles(HashMap<Id, ((u32, u32), Vec<String>)>);

impl Titles {
    pub fn clear(&mut self) {
        self.0.clear();
    }

    fn wrap(&mut self, id: Id, text: &str, px: f32, tr: f32, room: f32, rows: usize) -> &[String] {
        let key = (px as u32, room.to_bits() >> 10);
        let e = self.0.entry(id).or_insert_with(|| (key, Vec::new()));
        if e.0 != key || e.1.is_empty() {
            *e = (key, measure::wrap(text, px, tr, room, rows));
        }
        &e.1
    }
}

/// rect 是纸在屏上的矩形（物理像素）；p.k 是纸的尺寸单位（影、圆角跟着它），p.dpr 是系统缩放。
/// image：照片卡的图（满版铺进纸的圆角里）；title：中间档的标题和它的实例（地图档给 None）。
pub fn paint(p: &mut Painter, rect: Rect, paper: &NodeStyle, image: Option<&Arc<str>>, title: Option<(Id, &str)>, lod: &LodRule, titles: &mut Titles) {
    sheet::paint(p, rect, paper, paper.fill);
    if let Some(src) = image {
        let r = sheet::radius(paper, p.k, rect);
        let c = sheet::corner(paper.corner, r, rect, p.corner_min);
        sheet::photo(p.out, rect, [r, c], src, p.opacity);
        return;
    }
    let Some((id, title)) = title.filter(|(_, t)| !t.is_empty()) else { return };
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
    let rows = titles.wrap(id, title, px, t.tracking, w * rw, rows as usize);
    // 每行各自居中，一行一段字、不给宽度上限：宽度随缩放差一点浮点误差就会让渲染器的排版缓存每帧不中。
    p.k = p.dpr;
    let lh = px * t.line_height * p.dpr;
    let (cx, top) = ((rect[0] + rect[2]) / 2.0, (rect[1] + rect[3]) / 2.0 - lh * rows.len() as f32 / 2.0);
    for (i, row) in rows.iter().enumerate() {
        let rw = measure::width(row, px, t.tracking) * p.dpr;
        p.text(row, &ts, cx - rw / 2.0, top + lh * i as f32, f32::INFINITY, Align::Start, 1.0);
    }
}
