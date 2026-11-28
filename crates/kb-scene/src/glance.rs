//! 远看时的一张卡（restyle-v3.md 2.8，ui-redesign.md「远看规矩」细节档）：中间档、地图档的卡还是它自己——
//! 纸、卡面（淡色底、便利贴、卡纸、深色）、页签、边框、皮肤的装饰（色带、引号、行号栏、背卡）由 node.rs `paint_far` 和近看同一段画，
//! 只换纸上的字：正文这么小读不出，不画；标题放大写进装饰让过以后的内容区，压着和近看同样的标题装饰（荧光笔 / 下划线）。
//! 待办在标题前面一个方框（全做完是实心勾），照片卡是满版照片 + 底下一条纸边（近看的构图，名字写得下才写）。
//! 主人 2026-11-27：远看的卡不能都是同一张白卡 + 色条，要看得出各自的样子。
//! 标题按纸的单位排一次（lod.rs `title_size`：整句写得下的最大字号，封顶到中间档开头时屏上 title_max），缩放时整组跟着纸缩放，
//! 像一张图：字号连续变、断行不变，不每帧重找字号、重折行（主人 2026-11-27：缩放时字在抖）。
//! 屏上小到 [lod] title_min 才停在 title_min、按纸写满放得下的行、省略号收尾（宁可小也写全，少出省略号）；
//! 标题那块高不够写一行 [lod] read 的字就不写。字多的卡不留白（主人：字多的卡不能空白）。只画，不判断哪一档（board.rs 定）。

use std::{collections::HashMap, sync::Arc};

use kb_domain::Id;
use kb_theme::{NodeStyle, theme::LodRule};

use crate::{
    decor, doodle,
    draw::{Align, Prim, Rect},
    measure,
    painter::Painter,
};

/// 远看标题折好的行，每个实例一份。`world`：按纸的单位排的那一份（字号、行），键是纸的单位里可写的宽高，
/// 缩放不变就一直用；`small`：屏上小到 title_min 以后按屏上像素折的，键是（字号、可写的宽）。宽高丢掉 f32 尾数的低 10 位再当键
/// （相对差约 1/8000）：纸的屏上大小换回纸的单位只差浮点误差，按原值当键几乎每帧都不中。
/// 标题的字来自后台缓存、字号规则来自主题：白板和样式缓存同一把钥匙清（board/cards.rs）。
#[derive(Default)]
pub struct Titles(HashMap<Id, Title>);

#[derive(Default)]
struct Title {
    world: Option<((u32, u32, u64), World)>,
    small: Option<((u32, u32, usize, u64), Vec<String>)>,
}

struct World {
    size: f32,
    rows: Vec<String>,
}

impl Titles {
    pub fn clear(&mut self) {
        self.0.clear();
    }
}

fn key(a: f32, b: f32) -> (u32, u32) {
    (a.to_bits() >> 10, b.to_bits() >> 10)
}

fn style_fp(s: &NodeStyle) -> u64 {
    let mut h = 0xcbf2_9ce4_8422_2325u64;
    for v in [s.title.size.to_bits(), s.title.line_height.to_bits(), s.title.tracking.to_bits(), s.body.size.to_bits()] {
        h ^= u64::from(v);
        h = h.wrapping_mul(0x0000_0100_0000_01b3);
    }
    h
}

/// 按纸的单位排：字号（lod.rs `title_size`）；行数按高（照片卡的纸边只写一行）。
fn world(text: &str, s: &NodeStyle, [rw, rh]: [f32; 2], one: bool, lod: &LodRule) -> World {
    let t = &s.title;
    let size = crate::lod::title_size(text, t, s.body.size, [rw, rh], lod);
    let lines = measure::rows_in(rh, size, t.line_height).min(if one { 1 } else { usize::MAX });
    World { size, rows: measure::balanced(text, size, t.tracking, rw, lines) }
}

/// 远看时纸上的字一律不画（标题由 `paint` 另写）：node.rs `paint_far` 画纸和装饰之前先把样式过一遍。
/// 装饰里写字的（色带里的标题、大数字、行号）跟着透明度或"正文不显示"自己不写。
pub fn quiet(s: &mut NodeStyle) {
    for t in [&mut s.title, &mut s.body, &mut s.tag, &mut s.minor] {
        t.opacity = 0.0;
    }
    s.body.max_lines = 0.0;
}

/// 纸上要写的东西：标题（和它的实例）、照片、待办的完成情况（Some(全做完)，不是待办是 None）。
pub struct Face<'a> {
    pub title: Option<(Id, &'a str)>,
    pub image: Option<&'a Arc<str>>,
    pub todo: Option<bool>,
}

/// card：纸在屏上的矩形和 [圆角, 角形]；area：装饰让过以后的内容区（node.rs `paint_far` 给的，物理像素）。
/// s 是没过 `quiet` 的样式：标题的字色、字体、标题装饰、清单方框的线都从它取。p.k 是纸的尺寸单位，p.dpr 是系统缩放。
pub fn paint(p: &mut Painter, (rect, shape): (Rect, [f32; 2]), area: Rect, s: &NodeStyle, face: &Face, lod: &LodRule, titles: &mut Titles) {
    let mut area = area;
    // 有封面 / 照片：上部铺满图片（比例同 [frame.cover] top），下部居中放大写标题（卡片与白板略缩图共用）。
    if let Some(src) = face.image {
        let ph = (rect[3] - rect[1]) * p.theme.frame.cover.top;
        let photo = [rect[0], rect[1], rect[2], rect[1] + ph];
        p.out.push(Prim::Clip { rect, radius: shape[0], corner: shape[1] });
        p.out.push(Prim::Fill { rect: photo, radius: 0.0, corner: 1.0, color: p.theme.frame.stack.photo_fill.alpha(p.opacity) });
        p.out.push(Prim::Image { rect: photo, src: src.clone(), alpha: p.opacity });
        p.out.push(Prim::Unclip);
        area = [rect[0], photo[3], rect[2], rect[3]];
    }
    // 待办卡右上角未配置大角标贴纸时的兜底勾选徽章。
    if let Some(done) = face.todo {
        todo_badge(p, s, rect, lod, done);
    }
    let Some((id, title)) = face.title.filter(|(_, t)| !t.is_empty()) else { return };
    let t = &s.title;
    let (d, k) = (p.dpr, p.k);
    // z：纸的一个单位在屏上几个逻辑像素。可写的那块按纸的单位量（缩放时不变），标题按它排一次（`world`）。
    let z = k / d;
    let room = crate::lod::title_room([(area[2] - area[0]) / k, (area[3] - area[1]) / k], lod);
    let one = false;
    // 那块高不够写一行 read 的字：卡太小，不写标题（只剩纸）。
    if room[1] * z < lod.read * t.line_height || room[0] <= 0.0 {
        return;
    }
    let e = titles.0.entry(id).or_default();
    let fp = style_fp(s);
    let (rw_k, rh_k) = key(room[0], room[1]);
    let wk = (rw_k, rh_k, fp);
    let w = &match e.world.take() {
        Some(hit) if hit.0 == wk => e.world.insert(hit),
        _ => e.world.insert((wk, world(title, s, room, one, lod))),
    }
    .1;
    // 屏上不小于 title_min：用按纸排好的那一份，字号、行宽都乘 k（纸的单位 → 物理像素），跟着纸一起缩放。
    // 小于 title_min：停在 title_min（单位换成屏上逻辑像素，乘 d），按屏上可写的宽高折、写满放得下的行、省略号收尾；只有这一段缩放时会重折。
    let (size, unit, rows) = if w.size * z >= lod.title_min {
        (w.size, k, &w.rows)
    } else {
        let size = lod.title_min;
        let [rw, rh] = [room[0] * z, room[1] * z];
        let lines = measure::rows_in(rh, size, t.line_height).min(if one { 1 } else { usize::MAX });
        let (sz_k, rw_k) = key(size, rw);
        let sk = (sz_k, rw_k, lines, fp);
        if rw <= 0.0 || lines == 0 {
            return;
        }
        let rows = match e.small.take() {
            Some(hit) if hit.0 == sk => e.small.insert(hit),
            _ => e.small.insert((sk, measure::balanced(title, size, t.tracking, rw, lines))),
        };
        (size, d, &rows.1)
    };
    if rows.is_empty() {
        return;
    }
    let ts = kb_theme::TextStyle { size, weight: lod.title_weight, ..t.clone() };
    // 整组在内容区里横竖居中、各行左齐（近看标题是左齐的）；每行底下压同样的标题装饰（荧光笔 / 下划线，decor.rs，同近看），
    // 装饰的尺寸单位跟着字号放大，荧光笔伸出的量和字的比例同近看，颜色淡到 [lod] mark 成。每行一段字、不给宽度上限：
    // 渲染器按（字、字号、宽度上限）缓存排版、缩放只改变换，宽度随缩放差一点浮点误差就会每帧不中。
    let lh = size * t.line_height * unit;
    let widths: Vec<f32> = rows.iter().map(|r| measure::width(r, size, t.tracking) * unit).collect();
    let block = widths.iter().copied().fold(0.0, f32::max);
    let left = (area[0] + area[2]) / 2.0 - block / 2.0;
    let top = (area[1] + area[3]) / 2.0 - lh * rows.len() as f32 / 2.0;
    let hk = size / t.size * unit;
    for (i, w) in widths.iter().enumerate() {
        decor::line_marks(p.out, &s.hl, [left, *w], [top + lh * i as f32, lh], hk, p.opacity * lod.mark);
    }
    p.k = unit;
    for (i, row) in rows.iter().enumerate() {
        p.text(row, &ts, left, top + lh * i as f32, f32::INFINITY, Align::Start, 1.0);
    }
}

/// 待办卡远看右上角的圆形勾选图标：全部完成时用强调色实心底 + 纸色勾，未完成时用淡底 + 淡墨勾。
fn todo_badge(p: &mut Painter, s: &NodeStyle, rect: Rect, lod: &LodRule, done: bool) {
    let k = p.k;
    let short = (rect[2] - rect[0]).min(rect[3] - rect[1]);
    let b = (s.padding * k).min(short * 0.5);
    if b < lod.title_min * p.dpr {
        return;
    }
    let inset = s.padding * k * 0.5;
    let [x, y] = [rect[2] - inset - b, rect[1] + inset];
    let bg = if done { s.accent } else { s.fill2 };
    p.out.push(Prim::Fill { rect: [x, y, x + b, y + b], radius: b / 2.0, corner: 1.0, color: bg.alpha(p.opacity) });
    if let Some(g) = p.doodles.get("checkbox") {
        let inner = b * lod.check[0];
        let off = (b - inner) / 2.0;
        let sw = (s.strike.width * inner / s.minor.size).max(p.dpr);
        let fg = if done { s.fill.alpha(p.opacity) } else { s.tag.color.alpha(p.opacity) };
        doodle::paint(p.out, g, [x + off, y + off], inner, &doodle::Ink { ink: fg, paper: fg, tint: None, width: sw });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// P1-8：远看标题折行缓存键包含最大行数与字样式指纹，改字号/行数限制时立即重排而不返回过期折行。
    #[test]
    fn titles_cache_invalidates_when_lines_or_style_changes() {
        let theme = kb_theme::load(&[]).unwrap();
        let style = theme.look(kb_theme::Lod::Card, "note", &[], None, None, &[]).style;
        let mut larger = style;
        larger.title.size *= 2.0;
        assert_ne!(style_fp(&style), style_fp(&larger), "字号变化必须改变样式指纹");

        let mut cache = Titles::default();
        let (w, h) = (120.0f32, 80.0f32);
        let rect = [0.0, 0.0, w, h];
        let mut out1 = Vec::new();
        let mut p1 = Painter::new(&mut out1, &theme, 0.25, 1.0, 1, 1.0, [100.0, 100.0]);
        let face = Face { title: Some((Id(1), "这是一段足够长的测试标题用于验证折行缓存键")), image: None, todo: None };
        paint(&mut p1, (rect, [4.0, 1.0]), rect, &style, &face, &theme.lod, &mut cache);
        let first_key = cache.0.get(&Id(1)).and_then(|t| t.world.as_ref()).map(|(k, _)| *k);

        let mut out2 = Vec::new();
        let mut p2 = Painter::new(&mut out2, &theme, 0.25, 1.0, 1, 1.0, [100.0, 100.0]);
        paint(&mut p2, (rect, [4.0, 1.0]), rect, &larger, &face, &theme.lod, &mut cache);
        let second_key = cache.0.get(&Id(1)).and_then(|t| t.world.as_ref()).map(|(k, _)| *k);
        assert_ne!(first_key, second_key, "字样式变化必须失效并重建缓存键");
    }
}
