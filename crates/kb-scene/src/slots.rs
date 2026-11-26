//! 内容槽怎么画（design/visual.md 5.2a）：按皮肤的 slots 顺序从上往下排，放不下就截断——先少画几行，再丢掉后面的槽，不报错。
//! 粗墨横线（rule）也是一个槽：排在哪两槽之间，卡就从哪里分成上下两块，位置是皮肤数据，不是装饰代码。
//! 页脚（foot）钉在纸底：一道细线 + 一行等宽小字（出处或网址，没有就写日期）；什么都没有就不占地方，也没有功能名。
//! 实验室（lab/archive/old-canvas/slots.js 等）停在上一版"线描手账"，不再和这里对齐；纸卡的样子以这里和主题为准。

use kb_theme::{Align as SkinAlign, NodeStyle, Part, Skin, TextStyle};

use crate::{
    content::Content,
    draw::{Align, Rect},
    measure,
    painter::Painter,
    doodle,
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
        Part::Image => c.image,
        Part::Items => !c.items.is_empty(),
        Part::Formula => !c.formula.is_empty(),
        Part::Body => !c.body.is_empty(),
        Part::Source => !c.source.is_empty(),
        Part::Count => !c.count.is_empty(),
        Part::Rule => true,
        Part::Foot => false,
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

fn slot(p: &mut Painter, part: Part, s: &NodeStyle, skin: &Skin, c: &Content, b: Room, al: Align, mark: Mark) -> f32 {
    let detail = shown(&s.body);
    match part {
        Part::Title => title(p, s, c, b, al, mark),
        Part::Body => {
            let n = fit(p, &s.body, b.h);
            p.styled(&c.body, &c.body_spans, &s.body, b.x, b.y, b.w, al, n)
        }
        Part::Image if skin.far_image => image(p, s, c, b, al, skin.grow),
        _ if !detail => 0.0,
        Part::Sub => text(p, &c.sub, &s.tag, b, al),
        Part::Source => text(p, &format!("— {}", c.source), &s.tag, b, al),
        Part::Count => text(p, &c.count, &s.tag, b, al),
        Part::Formula => {
            let ts = TextStyle { font: kb_theme::Font::intern(p.font_mono), size: s.body.size * 1.12, ..s.body };
            text(p, &c.formula, &ts, b, al)
        }
        Part::Items => items(p, s, c, b, al),
        Part::Image => image(p, s, c, b, al, skin.grow),
        Part::Rule => rule(p, s, b, al),
        Part::Foot => 0.0,
    }
}

/// 清单：每行一个几何方框（strike 那支干净的墨线描边，边长 = 第二档字号 minor.size）；做完的方框实心墨，
/// 里面一个纸色的勾（[doodle.checkbox] 的路径，同样是干净线），字换成 ink2（tag 色）、划一条 strike。
/// 行高就是正文行高（待办皮肤把它设成 lh_row），行和行之间一道 sep 细线。
fn items(p: &mut Painter, s: &NodeStyle, c: &Content, mut b: Room, al: Align) -> f32 {
    if al == Align::Center {
        b.x -= b.w / 2.0;
    }
    let lh = line_h(p, &s.body);
    let n = (c.items.len() as f32).min(fit(p, &s.body, b.h)).max(0.0) as usize;
    let k = p.k;
    let (bx, sw) = (s.minor.size * k, s.strike.width * k);
    let gap = bx + s.padding * k * 0.5;
    let check = p.doodles.get("checkbox");
    for (i, (label, done)) in c.items.iter().take(n).enumerate() {
        let (y, sub) = (b.y + i as f32 * lh, i as u32);
        if i > 0 && s.sep.width > 0.0 {
            p.line(&polyline(&[[b.x, y], [b.x + b.w, y]], false), s.sep.color, s.sep.width * k, [0.0, 0.0], 10 + sub);
        }
        let top = y + (lh - bx) / 2.0;
        if *done {
            p.fill(&path::rect([b.x, top, b.x + bx, top + bx], 0.0), s.strike.color, kb_theme::FillMode::Solid);
            // 勾用干净的笔（p.pencil，不是画的线那支）：方框是几何的，勾跟着它。
            if let Some(d) = check.filter(|_| !p.dry) {
                let [r, g, bl, a] = s.fill.0;
                let paper = [r, g, bl, a * p.opacity];
                let ink = doodle::Ink { ink: paper, paper, tint: None, width: sw };
                doodle::paint(p.out, d, [b.x, top], bx, &ink, p.pencil, p.dpr, k, p.seed);
            }
        } else {
            let h = sw / 2.0;
            p.line(&path::rect([b.x + h, top + h, b.x + bx - h, top + bx - h], 0.0), s.strike.color, sw, [0.0, 0.0], 20 + sub);
        }
        let ts = if *done { TextStyle { color: s.tag.color, ..s.body } } else { s.body };
        p.text(label, &ts, b.x + gap, y, b.w - gap, Align::Start, 1.0);
        if *done {
            let w = (measure::width(label, s.body.size) * k).min(b.w - gap);
            let mid = y + lh / 2.0;
            p.line(&polyline(&[[b.x + gap, mid], [b.x + gap + w, mid]], false), s.strike.color, sw, [0.0, 0.0], 60 + sub);
        }
    }
    n as f32 * lh
}

/// 粗墨横线：内容区一样宽（左右都在内边距线上），实心矩形——几何线，没有抖动。远景不到这里。
fn rule(p: &mut Painter, s: &NodeStyle, b: Room, al: Align) -> f32 {
    let h = s.rule.width * p.k;
    if h <= 0.0 {
        return 0.0;
    }
    let x = if al == Align::Center { b.x - b.w / 2.0 } else { b.x };
    p.fill(&path::rect([x, b.y, x + b.w, b.y + h], 0.0), s.rule.color, kb_theme::FillMode::Solid);
    h
}

/// 图片槽：图是这张卡的主体，铺满内容区的宽（卡片内边距就是冲印照片的白边）。先铺一块 fill2（桌面色）的图位：
/// 图在后台解码，解好之前、文件不在时看到的就是它——没有画就留白，不拿图标顶替。远景不到这里（slot 里 detail 为假就不画）。
/// grow（皮肤数据）：铺满给它的高（layout 已经给后面的槽留出了地方），否则按宽的固定比例。
fn image(p: &mut Painter, s: &NodeStyle, c: &Content, b: Room, al: Align, grow: bool) -> f32 {
    let h = if grow { b.h } else { b.h.min(b.w * 0.62) };
    if h < s.padding * p.k {
        return 0.0;
    }
    let x = if al == Align::Center { b.x - b.w / 2.0 } else { b.x };
    let rect = [x, b.y, x + b.w, b.y + h];
    p.fill(&path::rect(rect, 0.0), s.fill2, kb_theme::FillMode::Solid);
    if let Some(src) = &c.image_src {
        p.image(rect, src);
    }
    h
}

/// 页脚写什么：出处（来源卡的网址、想法卡的"在哪想到"）优先，没有就写认出来的日期；都没有是空。
fn foot_text(c: &Content) -> &str {
    if c.source.is_empty() { &c.date } else { &c.source }
}

/// 槽和槽之间的空（屏幕像素）：内边距的一小半。
pub fn gap(pad: f32) -> f32 {
    pad * 0.45
}

/// 在 area（像素矩形）里按皮肤的 slots 顺序排内容。paper 是纸本身（页脚钉在它的底边上，装饰挪内容区时页脚不跟着挪）。
/// claimed 是被装饰拿去自己画的槽。
#[allow(clippy::too_many_arguments)]
pub fn layout(p: &mut Painter, s: &NodeStyle, skin: &Skin, c: &Content, paper: Rect, area: Rect, claimed: &[Part], mark: Mark) {
    let al = if skin.align == SkinAlign::Center { Align::Center } else { Align::Start };
    let pad = s.padding * p.k;
    let gap = gap(pad);
    let w = area[2] - area[0] - pad * 2.0;
    let x = if al == Align::Center { (area[0] + area[2]) / 2.0 } else { area[0] + pad };
    // 上下留白不超过"一行标题正好居中"所需，标签那么矮的形状里标题也放得下。
    let pv = pad.min(((area[3] - area[1] - line_h(p, &s.title)) / 2.0).max(0.0));
    let mut bottom = area[3] - pv;
    let foot = foot_text(c);
    let footed = skin.slots.contains(&Part::Foot) && !claimed.contains(&Part::Foot) && shown(&s.tag) && !foot.is_empty();
    if footed {
        // 页脚永远从内容区的左内边距起（不随居中），细线和字一样宽。
        let left = if al == Align::Center { x - w / 2.0 } else { x };
        let y = paper[3] - pad - line_h(p, &s.tag);
        let rule_y = y - gap;
        p.line(&polyline(&[[left, rule_y], [left + w, rule_y]], false), s.sep.color, s.sep.width * p.k, [0.0, 0.0], 5);
        p.text(foot, &s.tag, left, y, w, Align::Start, 1.0);
        bottom = bottom.min(rule_y - gap);
    }
    // 出处写进了页脚，就不再排成一个槽。
    let in_foot = footed && !c.source.is_empty();
    let names: Vec<Part> = skin.slots.iter().copied().filter(|n| !claimed.contains(n) && has(c, *n) && !(in_foot && *n == Part::Source)).collect();
    let col = Column { s, skin, c, x, w, al, gap, mark };
    let free = area[3] - area[1] - col.stack(p, &names, area[1] + pv, bottom, true);
    let top = if al == Align::Center { area[1] + free / 2.0 } else { area[1] + pv.min(free / 2.0) };
    col.stack(p, &names, top, bottom, false);
}

/// 一栏内容槽：从 top 往下排到 bottom 为止。
struct Column<'a> {
    s: &'a NodeStyle,
    skin: &'a Skin,
    c: &'a Content,
    x: f32,
    w: f32,
    al: Align,
    gap: f32,
    mark: Mark<'a>,
}

impl Column<'_> {
    /// 排 names，返回用掉的高（不含最后一道空）。dry：只量不画。
    /// 皮肤 grow 时图片槽先量出它后面的槽要多高，自己只拿剩下的。
    fn stack(&self, p: &mut Painter, names: &[Part], top: f32, bottom: f32, dry: bool) -> f32 {
        let mut y = top;
        for (i, &n) in names.iter().enumerate() {
            if bottom - y < self.gap {
                break;
            }
            let rest = if n == Part::Image && self.skin.grow { self.stack(p, &names[i + 1..], 0.0, f32::INFINITY, true) + self.gap } else { 0.0 };
            p.dry = dry;
            let h = slot(p, n, self.s, self.skin, self.c, Room { x: self.x, y, w: self.w, h: bottom - y - rest }, self.al, self.mark);
            if h > 0.0 {
                y += h + self.gap;
            }
        }
        p.dry = false;
        (y - top - self.gap).max(0.0)
    }
}

/// 圆角吃掉的角上空间：内容区按圆角 r（像素）的 29%（1 - 1/√2）往里缩，圆和胶囊里的字也不会出界。
/// 画（node.rs）和量（natural）都用这一份，量出来的高才正好装下画时的内容区。
pub fn inset(r: f32) -> f32 {
    r * 0.29
}

/// 内容自然要多高（像素，含上下内边距和圆角缩进）：自由文字按字算高、照片按画面比例算高都从这里量（fit.rs）。
/// 不含图片槽：图片的高由调用方按比例加。圆角按宽封顶（sheet::radius 的另一半按高封顶，高正是要量的，
/// 内容装得下的纸不会矮到那一步）。
pub fn natural(p: &mut Painter, s: &NodeStyle, skin: &Skin, c: &Content, width: f32) -> f32 {
    let al = if skin.align == SkinAlign::Center { Align::Center } else { Align::Start };
    let pad = s.padding * p.k;
    let inset = inset((s.radius * p.k).min(width / 2.0));
    let w = width - inset * 2.0;
    let names: Vec<Part> = skin.slots.iter().copied().filter(|n| *n != Part::Image && has(c, *n)).collect();
    let col = Column { s, skin, c, x: pad, w: w - pad * 2.0, al, gap: gap(pad), mark: &|_, _, _| {} };
    col.stack(p, &names, 0.0, f32::INFINITY, true) + (pad + inset) * 2.0
}
