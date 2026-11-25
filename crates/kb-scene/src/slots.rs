//! 内容槽怎么画（design/visual.md 5.2a），和实验室 lab/slots.js 一一对应：
//! 按皮肤的 slots 顺序从上往下排，放不下就截断——先少画几行，再丢掉后面的槽，不报错。类型标签固定在底部。

use kb_theme::{Align as SkinAlign, Decor, NodeStyle, Part, Rgba, Skin, TextStyle};

use crate::{
    content::Content,
    draw::{Align, Rect},
    measure,
    painter::Painter,
    path::{self, polyline},
};

/// 某一级上这种文字看不看得见（点和标签级把正文的 max_lines 设成 0）。
pub fn shown(ts: &TextStyle) -> bool {
    ts.opacity > 0.01 && ts.max_lines.round() >= 1.0
}

/// 一个槽能用的地方：左上角（居中时 x 是中线）、宽、剩下的高，像素。
#[derive(Clone, Copy)]
struct Room {
    x: f32,
    y: f32,
    w: f32,
    h: f32,
}

fn line_h(p: &Painter, ts: &TextStyle) -> f32 {
    ts.size * ts.line_height * p.k
}

fn fit(p: &Painter, ts: &TextStyle, h: f32) -> f32 {
    ts.max_lines.round().min(((h + 0.5) / line_h(p, ts)).floor())
}

fn text(p: &mut Painter, s: &str, ts: &TextStyle, b: Room, al: Align) -> f32 {
    let n = fit(p, ts, b.h);
    p.text(s, ts, b.x, b.y, b.w, al, n)
}

/// 问号章：一个小圆圈里一个字，跟在标题左边。
fn stamp(p: &mut Painter, s: &NodeStyle, glyph: &str, x: f32, y: f32, d: f32) {
    p.line(&path::rect([x, y, x + d, y + d], d), s.accent, s.stroke.width * p.k * 0.9, [0.0, 0.0], 7);
    let size = s.title.size * 0.8;
    let ts = TextStyle { color: s.accent, opacity: 1.0, size, weight: 700.0, line_height: d / (size * p.k), ..s.title };
    p.text(glyph, &ts, x + d / 2.0, y, d, Align::Center, 1.0);
}

fn has(c: &Content, part: Part) -> bool {
    match part {
        Part::Title => !c.title.is_empty(),
        Part::Sub => !c.sub.is_empty(),
        Part::Image => c.image,
        Part::Items => !c.items.is_empty(),
        Part::Formula => !c.formula.is_empty(),
        Part::Body => !c.body.is_empty(),
        Part::Source => !c.source.is_empty(),
        Part::Count => !c.count.is_empty(),
        Part::Tag => false,
    }
}

/// 标题压在荧光笔之类的装饰上面：写标题之前，把标题最后一行的矩形交给装饰（skins 的 title_mark）。
pub type Mark<'a> = &'a dyn Fn(&mut Painter, Rect);

/// 装饰给排版的几件事：标题的荧光笔、右上角小图标要让出的宽度、封面图槽里画不画小图标（没有 doodle 装饰的皮肤，样式 doodle 是插画）。
#[derive(Clone, Copy)]
struct Extra<'a> {
    mark: Mark<'a>,
    reserve: f32,
    art: bool,
}

/// 标题：先让装饰在字下面画一笔（荧光笔），再写字。
fn title(p: &mut Painter, s: &NodeStyle, c: &Content, b: Room, al: Align, ex: Extra) -> f32 {
    let b = if al == Align::Center { b } else { Room { w: b.w - ex.reserve, ..b } };
    let n = fit(p, &s.title, b.h);
    let lines = measure::wrap(&c.title, s.title.size, b.w / p.k, n.max(0.0) as usize);
    if let Some(last) = lines.last().filter(|_| !p.dry) {
        let lh = line_h(p, &s.title);
        let w = (measure::width(last, s.title.size) * p.k).min(b.w);
        let x = if al == Align::Center { b.x - w / 2.0 } else { b.x };
        let y = b.y + (lines.len() - 1) as f32 * lh;
        (ex.mark)(p, [x, y, x + w, y + lh]);
    }
    text(p, &c.title, &s.title, b, al)
}

/// 画一个槽，返回占用的高度（像素）。
fn slot(p: &mut Painter, part: Part, s: &NodeStyle, c: &Content, b: Room, al: Align, ex: Extra) -> f32 {
    let detail = shown(&s.body);
    match part {
        Part::Title if !c.mark.is_empty() && al != Align::Center && detail => {
            let d = line_h(p, &s.title) * 0.95;
            stamp(p, s, &c.mark, b.x, b.y, d);
            let gap = d + s.padding * p.k * 0.5;
            title(p, s, c, Room { x: b.x + gap, w: b.w - gap, ..b }, al, ex)
        }
        Part::Title => title(p, s, c, b, al, ex),
        Part::Body => text(p, &c.body, &s.body, b, al),
        _ if !detail => 0.0,
        Part::Sub => text(p, &c.sub, &s.tag, b, al),
        Part::Source => text(p, &format!("— {}", c.source), &s.tag, b, al),
        Part::Count => text(p, &c.count, &s.tag, b, al),
        Part::Formula => {
            let ts = TextStyle { font: kb_theme::Font::intern(p.font_mono), size: s.body.size * 1.12, ..s.body };
            text(p, &c.formula, &ts, b, al)
        }
        Part::Items => items(p, s, c, b, al),
        Part::Image => image(p, s, b, al, ex.art),
        Part::Tag => 0.0,
    }
}

fn items(p: &mut Painter, s: &NodeStyle, c: &Content, mut b: Room, al: Align) -> f32 {
    if al == Align::Center {
        b.x -= b.w / 2.0;
    }
    let lh = line_h(p, &s.body);
    let n = (c.items.len() as f32).min(fit(p, &s.body, b.h)).max(0.0) as usize;
    let bx = s.body.size * 0.85 * p.k;
    for (i, (label, done)) in c.items.iter().take(n).enumerate() {
        let i32_ = i as u32;
        let y = b.y + i as f32 * lh + (lh - bx) / 2.0;
        p.line(&path::rect([b.x, y, b.x + bx, y + bx], bx * 0.2), s.stroke.color, s.stroke.width * p.k * 0.8, [0.0, 0.0], 20 + i32_);
        if *done {
            let check = polyline(&[[b.x + bx * 0.15, y + bx * 0.5], [b.x + bx * 0.42, y + bx * 0.8], [b.x + bx * 1.05, y - bx * 0.1]], false);
            p.line(&check, s.accent, s.stroke.width * p.k * 1.2, [0.0, 0.0], 40 + i32_);
        }
        let ts = if *done { TextStyle { opacity: s.body.opacity * 0.55, ..s.body } } else { s.body };
        let gap = bx + s.padding * p.k * 0.5;
        p.text(label, &ts, b.x + gap, b.y + i as f32 * lh, b.w - gap, Align::Start, 1.0);
    }
    n as f32 * lh
}

/// 图片占位：样式有 doodle 名（封面）就画那幅线描插画，身后一团第二填充色；否则一座山、一个太阳，铅笔线画在第二填充色上。
fn image(p: &mut Painter, s: &NodeStyle, b: Room, al: Align, art: bool) -> f32 {
    let h = b.h.min(b.w * 0.62);
    if h < s.padding * p.k {
        return 0.0;
    }
    let x = if al == Align::Center { b.x - b.w / 2.0 } else { b.x };
    if art && !s.doodle.0.is_empty() {
        let size = h * 0.86;
        let at = [x + b.w / 2.0 - size / 2.0, b.y + h * 0.12];
        p.doodle(s.doodle.0, at, size, s.stroke.color, s.fill, Some(s.fill2), crate::skins::doodle_width(p.pencil, s.doodle_size.max(size / p.k)) * p.k);
        return h;
    }
    p.fill(&path::rect([x, b.y, x + b.w, b.y + h], s.padding * p.k * 0.2), s.fill2, kb_theme::FillMode::Solid, [0.0, 0.0]);
    let u = |fx: f32, fy: f32| [x + b.w * fx, b.y + h * fy];
    let width = s.stroke.width * p.k;
    let hills = polyline(&[u(0.08, 0.86), u(0.36, 0.42), u(0.55, 0.68), u(0.7, 0.5), u(0.92, 0.86)], true);
    p.line(&hills, s.accent, width, [0.0, 0.0], 60);
    let [sx, sy] = u(0.76, 0.24);
    let r = h * 0.1;
    p.line(&path::rect([sx - r, sy - r, sx + r, sy + r], r), s.accent, width, [0.0, 0.0], 61);
    h
}

/// 底部的类型标签：一枚小胶囊（标签的形式），里面平涂 fill2（@mid），描边是 accent（@line，鲜亮的马克笔色），字是 tag 字样。
/// 卡片本身可以没有边框，胶囊是纸上画的东西，描边宽和线描小图标同一支笔（[pencil] doodle_width 的一半）。
fn tag(p: &mut Painter, s: &NodeStyle, name: &str, x: f32, y: f32, w: f32, al: Align) -> f32 {
    let ts = &s.tag;
    let lh = line_h(p, ts);
    let k = p.k;
    let pad = ts.size * s.tag_pad[0] * k;
    let pw = (measure::width(name, ts.size) * k + 2.0 * pad).min(w);
    let x0 = if al == Align::Center { x - pw / 2.0 } else { x };
    let h = lh + ts.size * s.tag_pad[1] * k;
    if ts.opacity > 0.01 {
        let fade = |c: Rgba| Rgba([c.0[0], c.0[1], c.0[2], c.0[3] * ts.opacity]);
        let pill = path::rect([x0, y - h + lh, x0 + pw, y + lh], h / 2.0);
        p.fill(&pill, fade(s.fill2), kb_theme::FillMode::Solid, [0.0, 0.0]);
        p.line(&pill, fade(s.accent), p.pencil.doodle_width * 0.5 * k, [0.0, 0.0], 70);
    }
    p.text(name, ts, x0 + pw / 2.0, y - (h - lh) / 2.0, pw, Align::Center, 1.0);
    h
}

/// 在 area（像素矩形）里按皮肤的 slots 顺序排内容。claimed 是被装饰拿去自己画的槽。
#[allow(clippy::too_many_arguments)]
pub fn layout(p: &mut Painter, s: &NodeStyle, skin: &Skin, c: &Content, kind_name: &str, area: Rect, claimed: &[Part], mark: Mark) {
    let al = if skin.align == SkinAlign::Center { Align::Center } else { Align::Start };
    let corner = skin.decor.contains(&Decor::Doodle) && !s.doodle.0.is_empty();
    let ex = Extra { mark, reserve: if corner { s.doodle_size * 0.9 * p.k } else { 0.0 }, art: !corner };
    let pad = s.padding * p.k;
    let gap = pad * 0.45;
    let w = area[2] - area[0] - pad * 2.0;
    let x = if al == Align::Center { (area[0] + area[2]) / 2.0 } else { area[0] + pad };
    // 上下留白不超过"一行标题正好居中"所需，标签那么矮的形状里标题也放得下。
    let pv = pad.min(((area[3] - area[1] - line_h(p, &s.title)) / 2.0).max(0.0));
    let mut bottom = area[3] - pv;
    if skin.slots.contains(&Part::Tag) && !claimed.contains(&Part::Tag) && shown(&s.tag) {
        let y = bottom - line_h(p, &s.tag);
        bottom -= tag(p, s, kind_name, x, y, w, al) + gap;
    }
    let names: Vec<Part> = skin.slots.iter().copied().filter(|n| !claimed.contains(n) && has(c, *n)).collect();
    let run = |p: &mut Painter, top: f32, dry: bool| {
        p.dry = dry;
        let mut y = top;
        for &n in &names {
            if bottom - y < gap {
                break;
            }
            let h = slot(p, n, s, c, Room { x, y, w, h: bottom - y }, al, ex);
            if h > 0.0 {
                y += h + gap;
            }
        }
        p.dry = false;
        (y - top - gap).max(0.0)
    };
    let free = area[3] - area[1] - run(p, area[1] + pv, true);
    let top = if al == Align::Center { area[1] + free / 2.0 } else { area[1] + pv.min(free / 2.0) };
    run(p, top, false);
}
