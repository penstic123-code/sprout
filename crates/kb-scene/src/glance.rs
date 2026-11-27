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
    path,
};

/// 远看标题折好的行，每个实例一份。`world`：按纸的单位排的那一份（字号、行），键是纸的单位里可写的宽高，
/// 缩放不变就一直用；`small`：屏上小到 title_min 以后按屏上像素折的，键是（字号、可写的宽）。宽高丢掉 f32 尾数的低 10 位再当键
/// （相对差约 1/8000）：纸的屏上大小换回纸的单位只差浮点误差，按原值当键几乎每帧都不中。
/// 标题的字来自后台缓存、字号规则来自主题：白板和样式缓存同一把钥匙清（board/cards.rs）。
#[derive(Default)]
pub struct Titles(HashMap<Id, Title>);

#[derive(Default)]
struct Title {
    world: Option<((u32, u32), World)>,
    small: Option<((u32, u32), Vec<String>)>,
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

/// 按纸的单位排：字号（lod.rs `title_size`），待办让出前面的方框（按先找的字号）后比例变了、重找一次（只会更小，方框跟着它画、只会更窄）；
/// 行数按高（照片卡的纸边只写一行）。
fn world(text: &str, s: &NodeStyle, [rw, rh]: [f32; 2], todo: bool, one: bool, lod: &LodRule) -> World {
    let t = &s.title;
    let mut size = crate::lod::title_size(text, t, s.body.size, [rw, rh], lod);
    let lead = if todo { size * lod.check[1] } else { 0.0 };
    if todo {
        size = crate::lod::title_size(text, t, s.body.size, [(rw - lead).max(1.0), rh], lod).min(size);
    }
    let lines = measure::rows_in(rh, size, t.line_height).min(if one { 1 } else { usize::MAX });
    World { size, rows: measure::balanced(text, size, t.tracking, rw - lead, lines) }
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
    // 照片卡：照片铺满纸的上部，底下留一条和近看一样高的纸边（页脚那一行），名字写得下才写在纸边里。
    if let Some(src) = face.image {
        let foot = s.foot.row * p.k;
        let photo = [rect[0], rect[1], rect[2], rect[3] - foot];
        p.out.push(Prim::Clip { rect, radius: shape[0], corner: shape[1] });
        p.out.push(Prim::Image { rect: photo, src: src.clone(), alpha: p.opacity });
        p.out.push(Prim::Unclip);
        area = [rect[0], photo[3], rect[2], rect[3]];
    }
    let Some((id, title)) = face.title.filter(|(_, t)| !t.is_empty()) else { return };
    let t = &s.title;
    let (d, k) = (p.dpr, p.k);
    // z：纸的一个单位在屏上几个逻辑像素。可写的那块按纸的单位量（缩放时不变），标题按它排一次（`world`）。
    let z = k / d;
    let room = crate::lod::title_room([(area[2] - area[0]) / k, (area[3] - area[1]) / k], lod);
    let (todo, one) = (face.todo.is_some(), face.image.is_some());
    // 那块高不够写一行 read 的字：卡太小，不写标题（只剩纸）。
    if room[1] * z < lod.read * t.line_height || room[0] <= 0.0 {
        return;
    }
    let e = titles.0.entry(id).or_default();
    let wk = key(room[0], room[1]);
    let w = &match e.world.take() {
        Some(hit) if hit.0 == wk => e.world.insert(hit),
        _ => e.world.insert((wk, world(title, s, room, todo, one, lod))),
    }
    .1;
    // 屏上不小于 title_min：用按纸排好的那一份，字号、方框、行宽都乘 k（纸的单位 → 物理像素），跟着纸一起缩放。
    // 小于 title_min：停在 title_min（单位换成屏上逻辑像素，乘 d），按屏上可写的宽高折、写满放得下的行、省略号收尾；只有这一段缩放时会重折。
    let lead = |size: f32| if todo { size * lod.check[1] } else { 0.0 };
    let (size, unit, rows) = if w.size * z >= lod.title_min {
        (w.size, k, &w.rows)
    } else {
        let size = lod.title_min;
        let [rw, rh] = [room[0] * z - lead(size), room[1] * z];
        let lines = measure::rows_in(rh, size, t.line_height).min(if one { 1 } else { usize::MAX });
        let sk = key(size, rw);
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
    let lead = lead(size) * unit;
    let block = lead + widths.iter().copied().fold(0.0, f32::max);
    let left = (area[0] + area[2]) / 2.0 - block / 2.0 + lead;
    let top = (area[1] + area[3]) / 2.0 - lh * rows.len() as f32 / 2.0;
    if let Some(done) = face.todo {
        let b = size * lod.check[0] * unit;
        todo_box(p, s, [left - lead, top + (lh - b) / 2.0], b, done);
    }
    let hk = size / t.size * unit;
    for (i, w) in widths.iter().enumerate() {
        decor::line_marks(p.out, &s.hl, [left, *w], [top + lh * i as f32, lh], hk, p.opacity * lod.mark);
    }
    p.k = unit;
    for (i, row) in rows.iter().enumerate() {
        p.text(row, &ts, left, top + lh * i as f32, f32::INFINITY, Align::Start, 1.0);
    }
}

/// 待办的方框：和近看清单同一种几何方框（strike 那支干净线描边）；全做完是实心墨 + 纸色的勾（[doodle.checkbox]），同 slots.rs `items`。
fn todo_box(p: &mut Painter, s: &NodeStyle, [x, y]: [f32; 2], b: f32, done: bool) {
    let sw = (s.strike.width * b / s.minor.size).max(p.dpr);
    if done {
        p.out.push(Prim::Fill { rect: [x, y, x + b, y + b], radius: 0.0, corner: 1.0, color: s.strike.color.alpha(p.opacity) });
        if let Some(g) = p.doodles.get("checkbox") {
            let paper = s.fill.alpha(p.opacity);
            doodle::paint(p.out, g, [x, y], b, &doodle::Ink { ink: paper, paper, tint: None, width: sw });
        }
    } else {
        let h = sw / 2.0;
        p.line(&path::rect([x + h, y + h, x + b - h, y + b - h], 0.0), s.strike.color, sw, [0.0, 0.0], 20);
    }
}
