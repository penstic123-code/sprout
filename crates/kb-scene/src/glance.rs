//! 远看时的一张卡（restyle-v3.md 2.8，ui-redesign.md「远看规矩」细节档）：中间档、地图档的卡还是它自己——
//! 纸、卡面（淡色底、便利贴、卡纸、深色）、页签、边框、皮肤的装饰（色带、引号、行号栏、背卡）由 node.rs `paint_far` 和近看同一段画，
//! 只换纸上的字：正文这么小读不出，不画；标题放大写进装饰让过以后的内容区，压着和近看同样的标题装饰（荧光笔 / 下划线）。
//! 待办在标题前面一个方框（全做完是实心勾），照片卡是满版照片 + 底下一条纸边（近看的构图，名字写得下才写）。
//! 主人 2026-11-27：远看的卡不能都是同一张白卡 + 色条，要看得出各自的样子。
//! 标题版面（卡、封面、打开的框名同一个，`Titles::layout`）：按物件自己的单位排一次——整句写得下的最大字号（可封顶），
//! 放不下先多换行、再缩小到整句写得下；缩放时整组跟着物件缩放，像一张图：断行不变，不重排。
//! 卡和封面另有屏上最小字号 [lod] title_min（`Titles::on_paper`）：再小就停住，写满放得下的行、省略号收尾，字不出自己的纸。
//! 标题那块高不够写一行 [lod] read 的字就不写。字多的卡不留白（主人：字多的卡不能空白）。只画，不判断哪一档（board.rs 定）。

use std::{collections::HashMap, sync::Arc};

use kb_domain::Id;
use kb_theme::{NodeStyle, TextStyle, theme::LodRule};

use crate::{
    decor, doodle,
    draw::{Align, Prim, Rect},
    measure,
    painter::Painter,
};

/// 标题排好的版面，每个实例一份（卡和封面一处、打开的框名另一处，board/cards.rs）。键是可写的宽高（物件自己的单位）、
/// 留给小签张数的宽、字号上限和字样式指纹，缩放不变就一直用。宽高按"差不到 `TOLERANCE` 个最小单位就算同一个"比（`same`）：
/// 纸的屏上大小换回纸的单位只差浮点误差，按原值比几乎每帧都不中；按丢掉尾数低位分格比，落在格边上的值每帧在两格间跳，
/// 一屏几百张卡总有一两成每帧重排（量过：缩放时每帧一两百次 `fit`）。和存着的那份比差多少，没有格边。
/// 标题的字来自后台缓存、字号规则来自主题：白板和样式缓存同一把钥匙清（board/cards.rs）。
#[derive(Default)]
pub struct Titles(HashMap<Id, Title>);

struct Title {
    /// 可写的宽高（比的时候容浮点误差，`same`）和精确比的那几样（小签张数的宽、字号上限、字样式指纹）。
    room: [f32; 2],
    key: (u32, u32, u64),
    size: f32,
    rows: measure::Lines,
    /// 停在屏上最小字号时按屏上可写的宽高（同样容浮点误差）折的行：只有这一段缩放时会重折。
    small: Option<([f32; 2], u64, measure::Lines)>,
}

/// 两个宽高差不到多少个 f32 最小单位（ulp）算同一个：1024 个约是相对 1/8000，屏上看不出。
const TOLERANCE: u32 = 1024;

/// 两个正的宽高是不是同一个（容浮点误差）。正的 f32 按位当整数比就是按大小比，差多少位就是差多少个最小单位。
fn same(a: [f32; 2], b: [f32; 2]) -> bool {
    a.iter().zip(&b).all(|(x, y)| x.to_bits().abs_diff(y.to_bits()) <= TOLERANCE)
}

impl Titles {
    pub fn clear(&mut self) {
        self.0.clear();
    }

    /// 唯一的标题版面：(字号, 折好的行)，单位同 room。room 是可写的 [宽, 高]；side 是同一行里别的东西占的宽（字号的几倍，
    /// 跟着字号缩）；cap 是字号上限。字号取整句写得下的最大值（measure.rs `fit`），所以不截断。没地方写是 None。
    pub fn layout(&mut self, id: Id, text: &str, t: &TextStyle, [rw, rh]: [f32; 2], side: f32, cap: f32) -> Option<(f32, &[String])> {
        if text.is_empty() || rw <= 0.0 || rh <= 0.0 {
            return None;
        }
        let key = (side.to_bits(), cap.to_bits(), style_fp(t));
        let fresh = || {
            let size = crate::lod::title_size(text, t, [rw, rh], side, cap);
            Title { room: [rw, rh], key, size, rows: measure::balanced(text, size, t.tracking, rw - side * size, usize::MAX), small: None }
        };
        let e = self.0.entry(id).or_insert_with(fresh);
        if e.key != key || !same(e.room, [rw, rh]) {
            *e = fresh();
        }
        (e.size > 0.0).then_some((e.size, &e.rows[..]))
    }

    /// 卡和封面的标题：(字号, 一个字号单位几个逻辑像素, 行)。room、cap 是纸的单位，z 是纸的一个单位几个逻辑像素。
    /// `layout` 那一份屏上不小于 min 就照用；否则停在 min（单位就是逻辑像素，字号不随缩放变，渲染器的排版缓存照中），省略号收尾。
    fn on_paper(&mut self, id: Id, text: &str, t: &TextStyle, room: [f32; 2], cap: f32, z: f32, min: f32) -> Option<(f32, f32, &[String])> {
        let fits = self.layout(id, text, t, room, 0.0, cap).is_some_and(|(size, _)| size * z >= min);
        let e = self.0.get_mut(&id)?;
        if fits {
            return Some((e.size, z, &e.rows));
        }
        let [rw, rh] = room.map(|v| v * z);
        let lines = measure::rows_in(rh, min, t.line_height);
        if lines == 0 {
            return None;
        }
        let fp = style_fp(t);
        if e.small.as_ref().is_none_or(|s| s.1 != fp || !same(s.0, [rw, rh])) {
            e.small = Some(([rw, rh], fp, measure::balanced(text, min, t.tracking, rw, lines)));
        }
        e.small.as_ref().map(|s| (min, 1.0, &s.2[..]))
    }
}

/// 封面的纸单位：取宽 / 高里较大的那一比，让扁矮白板的标题不再被短边死压成极小字，
/// 而是按字数与白板真实宽高在 `title_room` 内自然自适应。
/// 画封面（frame.rs `index_card`）和判框收不收（space.rs `titles`）同一个数。
pub fn cover_unit(frame: [f32; 2], paper: [f32; 2]) -> f32 {
    (frame[0] / paper[0]).max(frame[1] / paper[1])
}

fn style_fp(t: &TextStyle) -> u64 {
    let mut h = 0xcbf2_9ce4_8422_2325u64;
    for v in [t.size.to_bits(), t.line_height.to_bits(), t.tracking.to_bits()] {
        h ^= u64::from(v);
        h = h.wrapping_mul(0x0000_0100_0000_01b3);
    }
    h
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
    paint_inner(p, (rect, shape), area, s, face, lod, titles, lod.read, 1.0);
}

/// 收起白板封面的图与标题：标题按同层统一透明度 `title_alpha` 同步淡出，矮框在能写下 `title_min` 的距离内仍保持清晰可读。
#[allow(clippy::too_many_arguments)]
pub fn paint_cover(p: &mut Painter, (rect, shape): (Rect, [f32; 2]), area: Rect, s: &NodeStyle, face: &Face, lod: &LodRule, titles: &mut Titles, title_alpha: f32) {
    paint_inner(p, (rect, shape), area, s, face, lod, titles, lod.title_min, title_alpha);
}

#[allow(clippy::too_many_arguments)]
fn paint_inner(p: &mut Painter, (rect, shape): (Rect, [f32; 2]), area: Rect, s: &NodeStyle, face: &Face, lod: &LodRule, titles: &mut Titles, min_read: f32, title_alpha: f32) {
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
    if title_alpha <= 0.0 {
        return;
    }
    let Some((id, title)) = face.title else { return };
    let t = &s.title;
    let k = p.k;
    // z：纸的一个单位在屏上几个逻辑像素。可写的那块按纸的单位量（缩放时不变），标题按它排一次。
    let z = k / p.dpr;
    let room = crate::lod::title_room([(area[2] - area[0]) / k, (area[3] - area[1]) / k], lod);
    // 那块高不够写一行最低可读字号：卡太小，不写标题（只剩纸）。
    if room[1] * z < min_read * t.line_height {
        return;
    }
    let cap = crate::lod::title_cap(s.body.size, lod);
    let Some((size, px, rows)) = titles.on_paper(id, title, t, room, cap, z, lod.title_min) else { return };
    let unit = px * p.dpr;
    let base = p.opacity;
    p.opacity = base * title_alpha;
    draw_rows(p, centred(area, &s.title, size, unit, rows), s, size, unit, rows, lod.mark, lod.title_weight);
    p.opacity = base;
}

/// 近看卡片的“标题占满”（T7，无正文卡默认 / 装饰主动选大标题）：复用 `Titles::layout` 的同一套居中放大排版。
/// 进出编辑时（slots.rs layout）它和普通标题之间缓：rest 是平时样子占多少（kb-motion 缓好的，1 就是大标题），
/// at、w 是编辑样子里普通标题的左上角和字栏宽（屏幕像素）。字号、位置、字重按 rest 插；
/// 两种排法折出的行一样时就是同一个标题在缩放，不一样时两份按 rest 交叉淡（两头各自正好是它那一种）。
pub(crate) fn paint_big_title(p: &mut Painter, area: Rect, s: &NodeStyle, title: &str, lod: &LodRule, rest: f32, at: [f32; 2], w: f32) {
    let k = p.k;
    let room = crate::lod::title_room([(area[2] - area[0]) / k, (area[3] - area[1]) / k], lod);
    let cap = crate::lod::title_cap(s.body.size, lod);
    let mut one = Titles::default();
    let Some((size, rows)) = one.layout(Id(0), title, &s.title, room, 0.0, cap) else { return };
    let big = centred(area, &s.title, size, k, rows);
    if rest >= 1.0 {
        draw_rows(p, big, s, size, k, rows, 1.0, lod.title_weight);
    } else {
        let t = &s.title;
        let mix = |a: f32, b: f32| kb_motion::ease::lerp(&a, &b, rest);
        let (now, weight, o) = (mix(t.size, size), mix(t.weight, lod.title_weight), [mix(at[0], big[0]), mix(at[1], big[1])]);
        let small = measure::wrap(p.shown(title), t.size, t.tracking, w / k, usize::MAX);
        let base = p.opacity;
        let fades: [(&[String], f32); 2] = if *small == *rows { [(rows, 1.0), (&[], 0.0)] } else { [(&small, 1.0 - rest), (rows, rest)] };
        for (r, a) in fades {
            p.opacity = base * a;
            draw_rows(p, o, s, now, k, r, 1.0, weight);
        }
        p.opacity = base;
    }
    p.k = k;
}

/// 多行大标题整组在 area 里横竖居中时的左上角（各行左齐）。
fn centred(area: Rect, t: &TextStyle, size: f32, unit: f32, rows: &[String]) -> [f32; 2] {
    let block = rows.iter().map(|r| measure::width(r, size, t.tracking) * unit).fold(0.0, f32::max);
    let lh = size * t.line_height * unit;
    [(area[0] + area[2]) / 2.0 - block / 2.0, (area[1] + area[3]) / 2.0 - lh * rows.len() as f32 / 2.0]
}

/// 把排好的多行大标题（含底下的荧光笔 / 下划线）从左上角 [left, top] 起画。
#[allow(clippy::too_many_arguments)]
fn draw_rows(p: &mut Painter, [left, top]: [f32; 2], s: &NodeStyle, size: f32, unit: f32, rows: &[String], mark_alpha: f32, weight: f32) {
    let t = &s.title;
    let ts = kb_theme::TextStyle { size, weight, ..t.clone() };
    // 各行左齐（近看标题是左齐的）；每行底下压同样的标题装饰（荧光笔 / 下划线，decor.rs，同近看），
    // 装饰的尺寸单位跟着字号放大，荧光笔伸出的量和字的比例同近看。每行一段字、不给宽度上限。
    let lh = size * t.line_height * unit;
    let widths: Vec<f32> = rows.iter().map(|r| measure::width(r, size, t.tracking) * unit).collect();
    let hk = size / t.size * unit;
    for (i, w) in widths.iter().enumerate() {
        decor::line_marks(p.out, &s.hl, [left, *w], [top + lh * i as f32, lh], hk, p.opacity * mark_alpha);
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
    if b < lod.badge_min * p.dpr {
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

    /// 屏上小于最小字号时停在最小字号（单位是逻辑像素），写不下的末行带省略号。
    #[test]
    fn small_title_stops_at_min_and_ellipsizes() {
        let theme = kb_theme::load(&[]).unwrap();
        let t = theme.look(kb_theme::Lod::Card, "note", &[], None, None, &[]).style.title;
        let mut cache = Titles::default();
        let long = "很长很长的标题".repeat(8);
        let (size, px, rows) = cache.on_paper(Id(1), &long, &t, [200.0, 120.0], 48.0, 0.2, 7.0).unwrap();
        assert_eq!((size, px), (7.0, 1.0));
        assert!(rows.last().unwrap().ends_with('…'));
    }

    /// P1-8：远看标题折行缓存键包含最大行数与字样式指纹，改字号/行数限制时立即重排而不返回过期折行。
    #[test]
    fn titles_cache_invalidates_when_lines_or_style_changes() {
        let theme = kb_theme::load(&[]).unwrap();
        let style = theme.look(kb_theme::Lod::Card, "note", &[], None, None, &[]).style;
        let mut larger = style;
        larger.title.size *= 2.0;
        assert_ne!(style_fp(&style.title), style_fp(&larger.title), "字号变化必须改变样式指纹");

        let mut cache = Titles::default();
        let (w, h) = (120.0f32, 80.0f32);
        let rect = [0.0, 0.0, w, h];
        let mut out1 = Vec::new();
        let mut p1 = Painter::new(&mut out1, &theme, 0.25, 1.0, 1, 1.0, [100.0, 100.0]);
        let face = Face { title: Some((Id(1), "这是一段足够长的测试标题用于验证折行缓存键")), image: None, todo: None };
        paint(&mut p1, (rect, [4.0, 1.0]), rect, &style, &face, &theme.lod, &mut cache);
        let first_key = cache.0.get(&Id(1)).map(|t| t.key);

        let mut out2 = Vec::new();
        let mut p2 = Painter::new(&mut out2, &theme, 0.25, 1.0, 1, 1.0, [100.0, 100.0]);
        paint(&mut p2, (rect, [4.0, 1.0]), rect, &larger, &face, &theme.lod, &mut cache);
        let second_key = cache.0.get(&Id(1)).map(|t| t.key);
        assert_ne!(first_key, second_key, "字样式变化必须失效并重建缓存键");
    }
}
