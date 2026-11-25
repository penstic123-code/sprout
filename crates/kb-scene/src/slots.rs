//! 内容槽怎么画（design/visual.md 5.2a）：按皮肤的 slots 顺序从上往下排，放不下就截断——先少画几行，再丢掉后面的槽，不报错。
//! 底部一行元信息：左边类别色点 + 功能名，右边写着的日期（宋体小字）。
//! 实验室（lab/slots.js 等）停在上一版"线描手账"，不再和这里对齐；纸卡的样子以这里和主题为准。

use kb_theme::{Align as SkinAlign, NodeStyle, Part, Skin, TextStyle};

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

fn has(c: &Content, part: Part) -> bool {
    match part {
        Part::Title => !c.title.is_empty(),
        Part::Sub => !c.sub.is_empty(),
        Part::Image => c.image.is_some(),
        Part::Items => !c.items.is_empty(),
        Part::Formula => !c.formula.is_empty(),
        Part::Body => !c.body.is_empty(),
        Part::Source => !c.source.is_empty(),
        Part::Count => !c.count.is_empty(),
        Part::Tag => false,
    }
}

/// 画一个槽，返回占用的高度（像素）。
/// 标题下面要画东西的装饰（想法卡的红笔刷线）：写标题之前，把标题最后一行的矩形和这个槽的左右边交给它。
pub type Mark<'a> = &'a dyn Fn(&mut Painter, Rect, [f32; 2]);

/// 标题：先让装饰在字下面画（不画进量高度那一遍），再写字。
fn title(p: &mut Painter, s: &NodeStyle, c: &Content, b: Room, al: Align, mark: Mark) -> f32 {
    let n = fit(p, &s.title, b.h);
    let lines = measure::wrap(&c.title, s.title.size, b.w / p.k, n.max(0.0) as usize);
    if let Some(last) = lines.last().filter(|_| !p.dry) {
        let lh = line_h(p, &s.title);
        let w = (measure::width(last, s.title.size) * p.k).min(b.w);
        let (x, room) = if al == Align::Center { (b.x - w / 2.0, [b.x - b.w / 2.0, b.x + b.w / 2.0]) } else { (b.x, [b.x, b.x + b.w]) };
        let y = b.y + (lines.len() - 1) as f32 * lh;
        mark(p, [x, y, x + w, y + lh], room);
    }
    text(p, &c.title, &s.title, b, al)
}

fn slot(p: &mut Painter, part: Part, s: &NodeStyle, c: &Content, b: Room, al: Align, mark: Mark) -> f32 {
    let detail = shown(&s.body);
    match part {
        Part::Title => title(p, s, c, b, al, mark),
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
        Part::Image => image(p, s, c, b, al),
        Part::Tag => 0.0,
    }
}

/// 清单：每项前一个手画小方框（画的线）；做完的方框里一个红勾（accent，画的线），字淡成 tag 色、划一条细线（几何线）。
fn items(p: &mut Painter, s: &NodeStyle, c: &Content, mut b: Room, al: Align) -> f32 {
    if al == Align::Center {
        b.x -= b.w / 2.0;
    }
    let lh = line_h(p, &s.body);
    let n = (c.items.len() as f32).min(fit(p, &s.body, b.h)).max(0.0) as usize;
    let k = p.k;
    let bx = s.body.size * 0.72 * k;
    let gap = bx + s.padding * k * 0.5;
    let width = p.pencil.doodle_width * 0.6 * k;
    for (i, (label, done)) in c.items.iter().take(n).enumerate() {
        let (y, i32_) = (b.y + i as f32 * lh, i as u32);
        let top = y + (lh - bx) / 2.0;
        p.brush(&path::rect([b.x, top, b.x + bx, top + bx], 0.0), s.body.color, width, 20 + i32_);
        let ts = if *done { TextStyle { color: s.tag.color, ..s.body } } else { s.body };
        p.text(label, &ts, b.x + gap, y, b.w - gap, Align::Start, 1.0);
        if *done {
            let check = polyline(&[[b.x + bx * 0.18, top + bx * 0.5], [b.x + bx * 0.45, top + bx * 0.82], [b.x + bx * 1.1, top - bx * 0.2]], false);
            p.brush(&check, s.accent, width * 1.2, 40 + i32_);
            let w = (measure::width(label, s.body.size) * k).min(b.w - gap);
            let mid = y + lh * 0.55;
            p.line(&polyline(&[[b.x + gap, mid], [b.x + gap + w, mid]], false), s.strike.color, s.strike.width * k, [0.0, 0.0], 60 + i32_);
        }
    }
    n as f32 * lh
}

/// 图片槽：图是这张卡的主体，铺满内容区的宽（卡片内边距就是冲印照片的白边）。先铺一块 fill2 的图位：
/// 图在后台解码，解好之前、文件不在时看到的就是它——没有画就留白，不拿图标顶替。远景不到这里（slot 里 detail 为假就不画）。
fn image(p: &mut Painter, s: &NodeStyle, c: &Content, b: Room, al: Align) -> f32 {
    let h = b.h.min(b.w * 0.62);
    if h < s.padding * p.k {
        return 0.0;
    }
    let x = if al == Align::Center { b.x - b.w / 2.0 } else { b.x };
    let rect = [x, b.y, x + b.w, b.y + h];
    p.fill(&path::rect(rect, 0.0), s.fill2, kb_theme::FillMode::Solid, [0.0, 0.0]);
    if let Some(Some(src)) = &c.image {
        p.image(rect, src);
    }
    h
}

/// 底部一行元信息：功能名前一个类别色点（tag_dot），右边是写着的日期（同样的小字）。返回占用的高度。
#[allow(clippy::too_many_arguments)]
fn caption(p: &mut Painter, s: &NodeStyle, name: &str, date: &str, x: f32, y: f32, w: f32, al: Align) -> f32 {
    let ts = &s.tag;
    let (lh, k) = (line_h(p, ts), p.k);
    let d = s.tag_dot.size[0] * k;
    let gap = if d > 0.0 { d + s.tag_dot.gap * k } else { 0.0 };
    let tw = measure::width(name, ts.size) * k + gap;
    let x0 = if al == Align::Center { x - tw / 2.0 } else { x };
    if d > 0.0 && ts.opacity > 0.01 {
        let cy = y + lh * 0.52;
        let [r, g, b, a] = s.tag_dot.color.0;
        p.fill(&path::rect([x0, cy - d / 2.0, x0 + d, cy + d / 2.0], d / 2.0), kb_theme::Rgba([r, g, b, a * ts.opacity]), kb_theme::FillMode::Solid, [0.0, 0.0]);
    }
    p.text(name, ts, x0 + gap, y, w - gap, Align::Start, 1.0);
    if !date.is_empty() && al != Align::Center {
        let dw = measure::width(date, ts.size) * k;
        p.text(date, ts, x + w - dw, y, dw + ts.size * k, Align::Start, 1.0);
    }
    lh
}

/// 在 area（像素矩形）里按皮肤的 slots 顺序排内容。claimed 是被装饰拿去自己画的槽。
#[allow(clippy::too_many_arguments)]
pub fn layout(p: &mut Painter, s: &NodeStyle, skin: &Skin, c: &Content, kind_name: &str, area: Rect, claimed: &[Part], mark: Mark) {
    let al = if skin.align == SkinAlign::Center { Align::Center } else { Align::Start };
    let pad = s.padding * p.k;
    let gap = pad * 0.45;
    let w = area[2] - area[0] - pad * 2.0;
    let x = if al == Align::Center { (area[0] + area[2]) / 2.0 } else { area[0] + pad };
    // 上下留白不超过"一行标题正好居中"所需，标签那么矮的形状里标题也放得下。
    let pv = pad.min(((area[3] - area[1] - line_h(p, &s.title)) / 2.0).max(0.0));
    let mut bottom = area[3] - pv;
    if skin.slots.contains(&Part::Tag) && !claimed.contains(&Part::Tag) && shown(&s.tag) {
        let y = bottom - line_h(p, &s.tag);
        bottom -= caption(p, s, kind_name, &c.date, x, y, w, al) + gap;
    }
    let names: Vec<Part> = skin.slots.iter().copied().filter(|n| !claimed.contains(n) && has(c, *n)).collect();
    let run = |p: &mut Painter, top: f32, dry: bool| {
        p.dry = dry;
        let mut y = top;
        for &n in &names {
            if bottom - y < gap {
                break;
            }
            let h = slot(p, n, s, c, Room { x, y, w, h: bottom - y }, al, mark);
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
