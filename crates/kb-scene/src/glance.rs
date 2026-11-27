//! 远看时的一张卡（restyle-v3.md 2.8，ui-redesign.md「远看规矩」细节档）：中间档、地图档的卡还是它自己——
//! 纸、卡面（淡色底、便利贴、卡纸、深色）、页签、边框、皮肤的装饰（色带、引号、行号栏、背卡）由 node.rs `paint_far` 和近看同一段画，
//! 只换纸上的字：正文这么小读不出，不画；标题放大写进装饰让过以后的内容区，压着和近看同样的标题装饰（荧光笔 / 下划线）。
//! 待办在标题前面一个方框（全做完是实心勾），照片卡是满版照片 + 底下一条纸边（近看的构图，名字写得下才写）。
//! 主人 2026-11-27：远看的卡不能都是同一张白卡 + 色条，要看得出各自的样子。
//! 标题按屏上字号排（整句写得下的最大字号、行数按高，封顶 [lod] title_max、不小于 read；取整后进排版缓存的键，缩放时不每帧重排），
//! read 还写不全才省略号；
//! 折好的行按实例留着（`Titles`），字号和宽没变就不再折，远看平移时一屏几千张卡不每帧折行、分配；
//! 字多的卡不缩小字、不留白（主人：字多的卡不能空白）。只画，不判断哪一档（board.rs 定）。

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

/// 远看标题折好的行，每个实例一份，键是（屏上字号、可写的宽）。宽丢掉 f32 尾数的低 10 位再当键（相对差约 1/8000）：
/// 平移时纸的屏上宽度只差浮点误差，按原值当键几乎每帧都不中；归档的差远小于估宽本身的误差，折出来的行一样。
/// 另记整句放得进的字号和可写宽之比（measure.rs `fit`）：和缩放无关，每张卡只算一次，缩放时不每帧重找。
/// 标题的字来自后台缓存、字号规则来自主题：白板和样式缓存同一把钥匙清（board/cards.rs）。
#[derive(Default)]
pub struct Titles(HashMap<Id, Title>);

struct Title {
    fit: f32,
    key: (u32, u32),
    rows: Vec<String>,
}

impl Titles {
    pub fn clear(&mut self) {
        self.0.clear();
    }

    fn get(&mut self, id: Id, text: &str, tr: f32, lh: f32, aspect: f32) -> &mut Title {
        self.0.entry(id).or_insert_with(|| Title { fit: measure::fit(text, tr, lh, aspect), key: (0, 0), rows: Vec::new() })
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
    // 屏上字号（逻辑像素）：整句写得下的最大字号（行数不限，可写区是内容区宽 title_room[0]、高 title_room[1]），封顶 title_max；
    // 宁可小一点、多折几行也写全，小到 read 为止；read 还写不全就按 read 写满放得下的行、省略号收尾（字多的卡不留白）。
    // 字号按 [lod] title_step 一档取整：排版缓存按字号分，缩放时一批标题不每一像素都重排一遍。照片卡的纸边窄，名字只写一行。待办的标题让出前面的方框（边长随字号）。
    let t = &s.title;
    let d = p.dpr;
    let [mut rw, rh] = crate::lod::title_room([(area[2] - area[0]) / d, (area[3] - area[1]) / d], lod);
    let e = titles.get(id, title, t.tracking, t.line_height, rh / rw);
    let clamp = |px: f32| ((px / lod.title_step).floor() * lod.title_step).min(lod.title_max).max(lod.read);
    let mut px = clamp(e.fit * rw);
    // 方框连后面的空占 check[1] 个字号：宽少了这么多，比例变了，整句放得进的字号重找一次（待办卡少，不缓存）。
    let lead = |px: f32| if face.todo.is_some() { px * lod.check[1] } else { 0.0 };
    if face.todo.is_some() {
        rw -= lead(px);
        px = clamp(measure::fit(title, t.tracking, t.line_height, rh / rw.max(1.0)) * rw).min(px);
    }
    let lines = measure::rows_in(rh, px, t.line_height).min(if face.image.is_some() { 1 } else { usize::MAX });
    if lines == 0 || rw <= 0.0 {
        return;
    }
    let ts = kb_theme::TextStyle { size: px, weight: lod.title_weight, ..t.clone() };
    let rows = e.wrap(title, px, t.tracking, rw, lines);
    // 整组在内容区里横竖居中、各行左齐（近看标题是左齐的）；每行底下压同样的标题装饰（荧光笔 / 下划线，decor.rs，同近看），
    // 装饰的尺寸单位跟着字号放大，荧光笔伸出的量和字的比例同近看，颜色淡到 [lod] mark 成。每行一段字、不给宽度上限：宽度随缩放差一点浮点误差，
    // 渲染器的排版缓存就会每帧不中。
    let lh = px * t.line_height * d;
    let widths: Vec<f32> = rows.iter().map(|r| measure::width(r, px, t.tracking) * d).collect();
    let lead = lead(px) * d;
    let block = lead + widths.iter().copied().fold(0.0, f32::max);
    let left = (area[0] + area[2]) / 2.0 - block / 2.0 + lead;
    let top = (area[1] + area[3]) / 2.0 - lh * rows.len() as f32 / 2.0;
    if let Some(done) = face.todo {
        let b = px * lod.check[0] * d;
        todo_box(p, s, [left - lead, top + (lh - b) / 2.0], b, done);
    }
    let hk = px / t.size * d;
    for (i, w) in widths.iter().enumerate() {
        decor::line_marks(p.out, &s.hl, [left, *w], [top + lh * i as f32, lh], hk, p.opacity * lod.mark);
    }
    p.k = d;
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
