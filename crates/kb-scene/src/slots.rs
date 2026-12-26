//! 内容槽怎么画（design/visual.md 5.2a）：按皮肤的 slots 顺序从上往下排，放不下就截断——先少画几行，再丢掉后面的槽，不报错。
//! 粗墨横线（rule）也是一个槽：排在哪两槽之间，卡就从哪里分成上下两块，位置是皮肤数据，不是装饰代码。
//! 页脚（foot）钉在纸底一行（样张 j）：皮肤 foot 写排哪几样——卡是"出处 · 链接图标 + 数 …… ⋯"，照片是"名字 …… 日期"；
//! 有内容的一样都没有就不占地方，"⋯"不单独出。没有分隔线。"⋯"的命中框由画页脚的那一回顺手给出（`layout` 返回，node.rs 交给白板登记，kb-app 点它开右键菜单）。
//! 实验室（lab/archive/old-canvas/slots.js 等）停在上一版"线描手账"，不再和这里对齐；纸卡的样子以这里和主题为准。

use kb_theme::{Align as SkinAlign, FootPart, HeadingStyle, NodeStyle, Part, Skin, TextStyle};

use crate::{
    card_ink,
    content::Content,
    draw::{Align, Prim, Rect},
    measure,
    decor,
    painter::{Painter, text_color},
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

fn fit(p: &Painter, ts: &TextStyle, h: f32) -> f32 {
    ts.max_lines.round().min(((h + 0.5) / ts.line(p.k)).floor())
}

/// 正文、清单、公式这类随卡片高低伸展的内容：看得见时按卡片剩下的高放满整行（改大卡片多露内容，改小截在整行上，ui-redesign.md「改大小」）；
/// 量自然高度（`natural`，h 无穷大）时不封顶：卡的高跟内容 = 全部内容（主人 2026-12-07，design/canvas-objects.md「卡多高」）；
/// 手拉矮的卡照旧截在整行上。max_lines 只决定看不看得见（`shown`）。
fn fill(p: &Painter, ts: &TextStyle, h: f32) -> f32 {
    if !shown(ts) {
        return 0.0;
    }
    if h.is_finite() { ((h + 0.5) / ts.line(p.k)).floor().max(0.0) } else { f32::from(u16::MAX) }
}

fn text(p: &mut Painter, s: &str, ts: &TextStyle, b: Room, al: Align) -> f32 {
    let n = fit(p, ts, b.h);
    p.text(s, ts, b.x, b.y, b.w, al, n)
}

fn has(c: &Content, part: Part) -> bool {
    match part {
        // 有正文、图片、清单或公式时，空标题不强制占行（例如默认无标题的 PDF 摘录卡）；完全空卡才画灰的"无标题"。编辑中两槽都排。
        Part::Title => c.editing || (!c.title.is_empty() && !c.repeated_title) || (!c.image && c.body.is_empty() && c.items.is_empty() && c.formula.is_empty()),
        Part::Sub => !c.sub.is_empty(),
        Part::Image => c.image,
        Part::Items => !c.items.is_empty(),
        Part::Formula => !c.formula.is_empty(),
        Part::Body => c.editing || !c.body.is_empty(),
        Part::Source => !c.source.is_empty(),
        Part::Count => !c.count.is_empty(),
        Part::Rule => true,
        Part::Foot => false,
    }
}

/// 标题：均衡分行——折成两行以上时，把宽收到行数不变的最窄（同 CSS `text-wrap: balance`，末行不单挂一个字）；
/// 先在每行字下面画标题装饰（荧光笔、下划线，[heading.*]），再写字。宽只按估宽（measure）二分几次，不碰字体。
fn title(p: &mut Painter, s: &NodeStyle, c: &Content, b: Room, al: Align, at: &mut Option<Rect>) -> f32 {
    let ts = &s.title;
    let shown = p.shown(&c.title);
    let n = fit(p, ts, b.h).max(0.0) as usize;
    let wrap = |w: f32| measure::wrap(shown, ts.size, ts.tracking, w, n);
    let cut = |lines: &[String]| lines.last().is_some_and(|l| l.ends_with('…')) && !shown.ends_with('…');
    let full = b.w / p.k;
    let mut lines = wrap(full);
    let mut w = full;
    if !c.editing && lines.len() > 1 && !cut(&lines) {
        let (mut lo, mut hi) = (full / lines.len() as f32, full);
        for _ in 0..6 {
            let mid = (lo + hi) / 2.0;
            let l = wrap(mid);
            if l.len() == lines.len() && !cut(&l) { hi = mid } else { lo = mid }
        }
        w = hi;
        lines = wrap(w);
    }
    let b = Room { w: w * p.k, ..b };
    if !p.dry {
        heading(p, &s.hl, ts, &lines, b, al);
    }
    let n = fit(p, ts, b.h);
    let h = p.title(&c.title, ts, b.x, b.y, b.w, al, n);
    if !p.dry {
        *at = Some(placed(b, al, h));
    }
    h
}

/// 一槽排在哪（屏幕像素矩形）：居中时 x 是中线。
fn placed(b: Room, al: Align, h: f32) -> Rect {
    let x = if al == Align::Center { b.x - b.w / 2.0 } else { b.x };
    [x, b.y, x + b.w, b.y + h]
}

/// 标题装饰压在字下面，一行一条（几何在 decor.rs，浮条胶囊同用）。
fn heading(p: &mut Painter, h: &HeadingStyle, ts: &TextStyle, lines: &[String], b: Room, al: Align) {
    let (k, lh) = (p.k, ts.line(p.k));
    for (i, l) in lines.iter().enumerate() {
        let w = (measure::width(l, ts.size, ts.tracking) * k).min(b.w);
        let x = if al == Align::Center { b.x - w / 2.0 } else { b.x };
        decor::line_marks(p.out, h, [x, w], [b.y + i as f32 * lh, lh], k, p.opacity);
    }
}

#[allow(clippy::too_many_arguments)]
fn slot(
    p: &mut Painter,
    part: Part,
    s: &NodeStyle,
    skin: &Skin,
    c: &Content,
    b: Room,
    al: Align,
    card: &Card,
    hits: &mut FootHits,
) -> f32 {
    let detail = shown(&s.body);
    match part {
        Part::Title => title(p, s, c, b, al, &mut hits.title),
        Part::Body => {
            let n = fill(p, &s.body, b.h);
            // 卡上有页上笔迹才记每块起在哪（笔迹按挂着的那块定位，card_ink.rs）。
            if !p.dry && !c.ink.is_empty() {
                hits.rows.extend(card_ink::block_rows(c, &s.body, [b.x, b.y, b.w], p.k, n));
            }
            let h = p.styled_links(&c.body, &c.body_spans, &c.body_links, &s.body, b.x, b.y, b.w, al, n, &mut hits.links);
            if !p.dry {
                hits.body = Some(placed(b, al, h));
            }
            h
        }
        Part::Image if skin.far_image => image(p, s, c, b, al, skin, card, &mut hits.play),
        _ if !detail => 0.0,
        Part::Sub => text(p, &c.sub, &s.tag, b, al),
        Part::Source => text(p, &format!("— {}", c.source), &s.tag, b, al),
        Part::Count => text(p, &c.count, &s.tag, b, al),
        Part::Formula => {
            let ts = TextStyle { font: kb_theme::Font::intern(p.font_mono), size: s.body.size * 1.12, ..s.body };
            let n = fill(p, &ts, b.h);
            p.text(&c.formula, &ts, b.x, b.y, b.w, al, n)
        }
        Part::Items => items(p, s, c, b, al, &mut hits.checks),
        Part::Image => image(p, s, c, b, al, skin, card, &mut hits.play),
        Part::Rule => rule(p, s, b, al),
        Part::Foot => 0.0,
    }
}

/// 清单：每行一个几何方框（strike 那支干净的墨线描边，边长 = 第二档字号 minor.size）；做完的方框实心墨，
/// 里面一个纸色的勾（[doodle.checkbox] 的路径，同样是干净线），字换成 ink2（tag 色）、划一条 strike。
/// 行高就是正文行高（待办皮肤把它设成 lh_row），行和行之间一道 sep 细线。
fn items(p: &mut Painter, s: &NodeStyle, c: &Content, mut b: Room, al: Align, checks: &mut Vec<(usize, Rect)>) -> f32 {
    if al == Align::Center {
        b.x -= b.w / 2.0;
    }
    let lh = s.body.line(p.k);
    let n = (c.items.len() as f32).min(fill(p, &s.body, b.h)).max(0.0) as usize;
    let k = p.k;
    let (bx, sw) = (s.minor.size * k, s.strike.width * k);
    let gap = bx + s.padding * k * 0.5;
    let check = p.doodles.get("checkbox");
    for (i, (label, done)) in c.items.iter().take(n).enumerate() {
        let (y, sub) = (b.y + i as f32 * lh, i as u32);
        if !p.dry {
            checks.push((i, [b.x, y, b.x + gap, y + lh]));
        }
        if i > 0 && s.sep.width > 0.0 {
            p.line(&polyline(&[[b.x, y], [b.x + b.w, y]], false), s.sep.color, s.sep.width * k, [0.0, 0.0], 10 + sub);
        }
        let top = y + (lh - bx) / 2.0;
        if *done {
            p.fill(&path::rect([b.x, top, b.x + bx, top + bx], 0.0), s.strike.color, kb_theme::FillMode::Solid);
            if let Some(d) = check.filter(|_| !p.dry) {
                let [r, g, bl, a] = s.fill.0;
                let paper = [r, g, bl, a * p.opacity];
                let ink = doodle::Ink { ink: paper, paper, tint: None, width: sw };
                doodle::paint(p.out, d, [b.x, top], bx, &ink);
            }
        } else {
            let h = sw / 2.0;
            p.line(&path::rect([b.x + h, top + h, b.x + bx - h, top + bx - h], 0.0), s.strike.color, sw, [0.0, 0.0], 20 + sub);
        }
        let ts = if *done { TextStyle { color: s.tag.color, ..s.body } } else { s.body };
        p.text(label, &ts, b.x + gap, y, b.w - gap, Align::Start, 1.0);
        if *done {
            let w = (measure::width(label, s.body.size, s.body.tracking) * k).min(b.w - gap);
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

/// 图片槽：图是这张卡的主体，铺满内容区的宽。先铺一块 fill2（桌面色）的图位：图在后台解码，解好之前看到的就是它；
/// 渲染器报解不开（文件不在、坏图）的，图位正中加一枚淡墨的图片线图（[photo]）。远景不到这里（slot 里 detail 为假就不画）。
/// 图从不裁（design/canvas-objects.md「卡多高」）：知道比例（`image_want`）就按比例要高，给的高不够时整张图按比例缩小、居中；
/// 不知道比例时 grow（皮肤数据）铺满给它的高（layout 已经给后面的槽留出了地方），否则按 [photo] ratio。
/// bleed（满版照片，restyle-v3.md 2.4）：图不留边，从卡顶铺到两边，裁进卡的圆角和角形；占的高仍从槽顶量起。
#[allow(clippy::too_many_arguments)]
fn image(p: &mut Painter, s: &NodeStyle, c: &Content, b: Room, al: Align, skin: &Skin, card: &Card, play: &mut Option<Rect>) -> f32 {
    let want = image_want(c, b, skin, card);
    let h = match want {
        Some(want) => want.min(b.h),
        None if skin.grow && b.h.is_finite() => b.h,
        None => b.h.min(b.w * p.theme.photo.ratio),
    };
    if h < s.padding * p.k {
        return 0.0;
    }
    let x = if al == Align::Center { b.x - b.w / 2.0 } else { b.x };
    let [cx0, cy0, cx1, _] = card.rect;
    let short = want.is_some_and(|w| w > h + 0.5);
    let (rect, clip) = match (short, c.aspect) {
        // 高不够（手拉矮了的卡）：按比例缩小，居中在槽里。
        (true, Some(a)) => {
            let w = (h * a).min(b.w);
            let x0 = x + (b.w - w) / 2.0;
            ([x0, b.y, x0 + w, b.y + h], false)
        }
        _ if skin.bleed => ([cx0, cy0, cx1, b.y + h], true),
        _ => ([x, b.y, x + b.w, b.y + h], false),
    };
    if p.dry {
        return h;
    }
    if clip {
        p.out.push(Prim::Clip { rect: card.rect, radius: card.shape[0], corner: card.shape[1] });
    }
    p.fill(&path::rect(rect, 0.0), s.fill2, kb_theme::FillMode::Solid);
    // 解不开的图：图位正中一枚淡墨的图片线图（[photo]），不是一块空白；视频在图位正中画播放按钮。
    match &c.image_src {
        Some(_) if card.missing => placeholder(p, rect),
        Some(src) => p.image(rect, src),
        None if c.media.as_deref().and_then(kb_domain::media::Media::of) == Some(kb_domain::media::Media::Video) => {
            *play = video_play(p, s, rect);
        }
        None => {}
    }
    if clip {
        p.out.push(Prim::Unclip);
    }
    h
}

/// 整张图不裁要多高（槽顶量起，像素）：宽 / 比例；满版的图从卡顶铺到卡两边，所以按卡宽算、再减去卡顶到槽顶那一截。
/// 量（natural）和画用这同一条，放进来的照片的高就正好是图的比例。不知道比例是 None。
fn image_want(c: &Content, b: Room, skin: &Skin, card: &Card) -> Option<f32> {
    let a = c.aspect.filter(|a| *a > 0.0)?;
    Some(if skin.bleed { (card.rect[2] - card.rect[0]) / a - (b.y - card.rect[1]) } else { b.w / a })
}

/// 视频卡图位正中的圆形播放按钮（纸色底、细边、实心三角 [doodle.play]），返回它的命中矩形。
fn video_play(p: &mut Painter, s: &NodeStyle, rect: Rect) -> Option<Rect> {
    let ph = &p.theme.photo;
    let g = p.theme.doodle.get("play")?;
    let span = (rect[2] - rect[0]).min(rect[3] - rect[1]);
    let btn = (ph.size * 2.0 * p.k).min(span / 2.0);
    if btn < ph.size * p.dpr {
        return None;
    }
    let cx = (rect[0] + rect[2]) / 2.0;
    let cy = (rect[1] + rect[3]) / 2.0;
    let r = btn / 2.0;
    let hit = [cx - r, cy - r, cx + r, cy + r];
    p.out.push(Prim::Fill { rect: hit, radius: r, corner: 1.0, color: p.fade(s.fill) });
    p.line(&path::rect(hit, r), s.edge.color, ph.width * p.dpr, [0.0, 0.0], 70);
    let icon = btn / 2.0;
    let at = [cx - icon / 2.0, cy - icon / 2.0];
    crate::doodle::paint(p.out, g, at, icon, &crate::doodle::Ink { ink: s.title.color.alpha(p.opacity), paper: [0.0; 4], tint: None, width: ph.width * p.dpr });
    Some(hit)
}

/// 解不开的图：图位 rect 正中一枚淡墨的图片线图（[photo]）。白板上的照片卡和页上的照片（page/photo.rs）同这一处。
pub(crate) fn placeholder(p: &mut Painter, rect: Rect) {
    let ph = &p.theme.photo;
    if let Some(g) = p.theme.doodle.get(&ph.glyph) {
        let size = ph.size * p.dpr;
        let at = [(rect[0] + rect[2] - size) / 2.0, (rect[1] + rect[3] - size) / 2.0];
        crate::doodle::paint(p.out, g, at, size, &crate::doodle::Ink { ink: ph.color.alpha(p.opacity), paper: [0.0; 4], tint: None, width: ph.width * p.dpr });
    }
}

/// 卡本身（满版照片要裁进去）：屏上矩形、[圆角, 角形 k]；missing：这张卡的图渲染器解不开（kb-render 报的，图位画占位）。
pub struct Card {
    pub rect: Rect,
    pub shape: [f32; 2],
    pub missing: bool,
}

/// 页脚里一样要写的字（链接是图标后面的数）；空 = 这一样没有内容。撑开和"⋯"不算内容。
fn foot_str(c: &Content, f: FootPart) -> &str {
    match f {
        FootPart::Source => &c.source,
        FootPart::Title => &c.title,
        FootPart::Date => &c.date,
        // 卡片类型已取消前端显示，统一改为浮条"装饰"选项。
        FootPart::Kind => "",
        FootPart::Links => &c.links,
        FootPart::Spring | FootPart::More => "",
    }
}

/// 这张卡画不画页脚：皮肤排了页脚、没被装饰拿走、这一级写得出角注字，而且 foot 里至少一样有内容。
fn footed(s: &NodeStyle, skin: &Skin, c: &Content, claimed: &[Part]) -> bool {
    skin.slots.contains(&Part::Foot) && !claimed.contains(&Part::Foot) && shown(&s.tag) && skin.foot.iter().any(|f| !foot_str(c, *f).is_empty())
}

/// 写进页脚的字不再排成槽（出处、照片的名字）。
fn in_foot(skin: &Skin, c: &Content, part: Part) -> bool {
    let f = match part {
        Part::Source => FootPart::Source,
        Part::Title => FootPart::Title,
        _ => return false,
    };
    skin.foot.contains(&f) && !foot_str(c, f).is_empty()
}

/// 页脚里的一样排在哪：左边 x、字最多写到 x + room。
struct Place {
    part: FootPart,
    x: f32,
    room: f32,
}

/// 页脚一行：钉在纸底、高 row，左右离纸边 inset；spring 之前的从左排，之后的从右排，相邻两样空 gap。
/// 左边的字最后排，挤不下就截断（省略号），右边的图标和数不截。返回各样的位置和这一行的竖直中线。
fn foot_places(s: &NodeStyle, skin: &Skin, c: &Content, paper: Rect, k: f32) -> (Vec<Place>, f32) {
    let (f, ts) = (&s.foot, &s.tag);
    let (icon, gap) = (f.icon * k, f.gap * k);
    let mid = paper[3] - f.row * k / 2.0;
    let (left, right) = (paper[0] + f.inset * k, paper[2] - f.inset * k);
    let width = |part: FootPart| -> f32 {
        let tw = |t: &str| measure::width(t, ts.size, ts.tracking) * k;
        match part {
            FootPart::Links => icon + gap + tw(&c.links),
            FootPart::More => icon,
            _ => tw(foot_str(c, part)),
        }
    };
    let split = skin.foot.iter().position(|x| *x == FootPart::Spring).unwrap_or(skin.foot.len());
    let shows = |x: &FootPart| *x != FootPart::Spring && (*x == FootPart::More || !foot_str(c, *x).is_empty());
    let mut places = Vec::new();
    // 右边一组从右往左排，记下它占到哪里，左边的字截到那里为止。
    // 右侧不截断：room 留出 1em 余量，避免 right - (right - w) 再除以 k 的浮点舍入误差让日期等短字在缩放时偶发折成"…"闪烁。
    let mut x = right;
    for &part in skin.foot[split..].iter().rev().filter(|x| shows(x)) {
        let w = width(part);
        places.push(Place { part, x: x - w, room: right - (x - w) + ts.size * k });
        x -= w + gap;
    }
    let limit = x;
    let mut x = left;
    for &part in skin.foot[..split].iter().filter(|x| shows(x)) {
        if x >= limit {
            break;
        }
        places.push(Place { part, x, room: limit - x });
        x += width(part) + gap;
    }
    (places, mid)
}

/// 卡面上点得到的几样（屏幕像素命中框，画卡片的那一回顺手给出）："⋯"、待办方框、音视频播放/暂停钮、录音卡可拖动波形条、正文双链；
/// 还有标题、正文两槽排在哪：编辑时输入框就盖在这里（node.rs `edit_box`），编辑和平时是同一次排版，收掉编辑卡面不变。
#[derive(Clone, Default)]
pub struct FootHits {
    pub title: Option<Rect>,
    pub body: Option<Rect>,
    pub more: Option<Rect>,
    pub checks: Vec<(usize, Rect)>,
    pub play: Option<Rect>,
    pub wave: Option<Rect>,
    pub links: Vec<(kb_domain::Id, Rect)>,
    /// 正文里每块（笔记里第几块）起在卡上的屏幕 y；只在卡上有页上笔迹时记（card_ink.rs 按它放笔迹）。
    pub rows: Vec<(usize, f32)>,
}

/// 画页脚一行。字和图标同一个颜色（tag）。"⋯"的命中框：图标左右各让半个 gap、占满页脚一行的高。
fn foot(p: &mut Painter, s: &NodeStyle, skin: &Skin, c: &Content, paper: Rect) -> FootHits {
    let (places, mid) = foot_places(s, skin, c, paper, p.k);
    let mut hits = FootHits::default();
    let (icon, half_gap, half_row) = (s.foot.icon * p.k, s.foot.gap * p.k / 2.0, s.foot.row * p.k / 2.0);
    for pl in places {
        foot_item(p, s, c, pl.part, pl.x, mid, pl.room);
        if pl.part == FootPart::More {
            hits.more = Some([pl.x - half_gap, mid - half_row, pl.x + icon + half_gap, mid + half_row]);
        }
    }
    hits
}

/// 照片卡近看 ↔ 远看过渡时单独淡出页脚一行（与近看 `layout` 同一套位置）。
pub(crate) fn paint_foot(p: &mut Painter, s: &NodeStyle, skin: &Skin, c: &Content, rect: Rect, r: f32) -> FootHits {
    if !footed(s, skin, c, &[]) {
        return FootHits::default();
    }
    let ins = inset(r);
    let paper = [rect[0] + ins, rect[1] + ins, rect[2] - ins, rect[3] - ins];
    foot(p, s, skin, c, paper)
}

/// 页脚里的一样，左边在 x、竖直居中在 mid；字最多写到 x + room（量宽是估的，给它的是到边为止的地方，不是量出来的宽，免得自己被省略号截掉）。
fn foot_item(p: &mut Painter, s: &NodeStyle, c: &Content, part: FootPart, x: f32, mid: f32, room: f32) {
    let (k, ts) = (p.k, &s.tag);
    let (icon, lh) = (s.foot.icon * k, ts.line(p.k));
    let glyph = |p: &mut Painter, name: &str, at: f32| {
        if let Some(d) = p.doodles.get(name) {
            let ink = p.fade(text_color(ts));
            let ink = doodle::Ink { ink, paper: ink, tint: None, width: s.foot.line * k };
            doodle::paint(p.out, d, [at, mid - icon / 2.0], icon, &ink);
        }
    };
    match part {
        FootPart::More => glyph(p, "more", x),
        FootPart::Links => {
            glyph(p, "link", x);
            let at = x + icon + s.foot.gap * k;
            p.text(&c.links, ts, at, mid - lh / 2.0, x + room - at, Align::Start, 1.0);
        }
        _ => {
            p.text(foot_str(c, part), ts, x, mid - lh / 2.0, room, Align::Start, 1.0);
        }
    }
}

/// 槽和槽之间的空（屏幕像素）：内边距的一小半。
pub fn gap(pad: f32) -> f32 {
    pad * 0.45
}

/// 在 area（像素矩形）里按皮肤的 slots 顺序排内容。paper 是纸本身（页脚钉在它的底边上，装饰挪内容区时页脚不跟着挪）。
/// claimed 是被装饰拿去自己画的槽。返回页脚里点得到的命中框（没画页脚时都是 None）。
#[allow(clippy::too_many_arguments)]
pub fn layout(p: &mut Painter, s: &NodeStyle, skin: &Skin, c: &Content, paper: Rect, area: Rect, claimed: &[Part], card: &Card) -> FootHits {
    let al = if skin.align == SkinAlign::Center { Align::Center } else { Align::Start };
    let pad = s.padding * p.k;
    let gap = gap(pad);
    let tb = text_box(s, area, p.k);
    let (w, pv) = (tb[2] - tb[0], tb[1] - area[1]);
    let x = if al == Align::Center { (area[0] + area[2]) / 2.0 } else { tb[0] };
    let mut bottom = tb[3];
    let footed = footed(s, skin, c, claimed);
    let mut hits = FootHits::default();
    if footed {
        // 页脚按纸本身排（不随居中、不随装饰挪内容区），内容排到这一行的上沿为止。
        if !p.dry {
            hits = foot(p, s, skin, c, paper);
        }
        bottom = bottom.min(paper[3] - s.foot.row * p.k);
    }
    let names: Vec<Part> = skin.slots.iter().copied().filter(|n| !claimed.contains(n) && has(c, *n) && !(footed && in_foot(skin, c, *n))).collect();
    let col = Column { s, skin, c, x, w, al, gap, card };
    let free = area[3] - area[1] - col.stack(p, &names, area[1] + pv, bottom, true, &mut FootHits::default());
    // 只有标题的卡标题上下居中；有别的槽或正在编辑时从上往下排（打正文第一字时不跳动）。
    let solo = !c.editing && names.contains(&Part::Title) && names.iter().all(|&n| n == Part::Title || (n == Part::Body && c.body.is_empty()));
    let top = if al == Align::Center || solo { area[1] + free / 2.0 } else { area[1] + pv.min(free / 2.0) };
    // T7 标题占满：装饰主动选了"大标题"，或有底纸的纯标题卡 → 走 glance 同一套居中放大标题。
    // 编辑中照常排（输入框盖在普通标题上）；进出编辑那一下按 s.typing（kb-motion 缓的）在两种样子之间缓。
    let rest = 1.0 - s.typing;
    if (big_title(skin) || (solo && s.fill.0[3] > 0.0)) && rest > 0.0 && !c.far_title().is_empty() {
        if !p.dry {
            let big_area = [area[0], area[1], area[2], bottom.min(area[3])];
            let left = if al == Align::Center { x - w / 2.0 } else { x };
            crate::glance::paint_big_title(p, big_area, s, c.far_title(), &p.theme.lod, rest, [left, top], w);
        }
        return hits;
    }
    col.stack(p, &names, top, bottom, false, &mut hits);
    hits
}

/// 卡面只写一个居中放大的标题（T7「大标题」：标题装饰 [heading.big] 给皮肤加上 TitleFill）。排版（layout）和浮条缩样（mini.rs）同这一条。
pub fn big_title(skin: &Skin) -> bool {
    skin.decor.contains(&kb_theme::Decor::TitleFill)
}

/// 内容区 area 里的字栏（屏幕像素）：左右让出内边距，上下留白不超过"一行标题正好居中"所需（标签那么矮的形状里标题也放得下）。
/// 槽从它的顶往下排；卡上的页上笔迹按它对齐（card_ink.rs）。
pub fn text_box(s: &NodeStyle, area: Rect, k: f32) -> Rect {
    let pad = s.padding * k;
    let pv = pad.min(((area[3] - area[1] - s.title.line(k)) / 2.0).max(0.0));
    [area[0] + pad, area[1] + pv, area[2] - pad, area[3] - pv]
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
    card: &'a Card,
}

impl Column<'_> {
    /// 排 names，返回用掉的高（不含最后一道空）。dry：只量不画。
    /// 皮肤 grow 时图片槽先量出它后面的槽要多高，自己只拿剩下的。
    #[allow(clippy::too_many_arguments)]
    fn stack(&self, p: &mut Painter, names: &[Part], top: f32, bottom: f32, dry: bool, hits: &mut FootHits) -> f32 {
        let mut y = top;
        for (i, &n) in names.iter().enumerate() {
            if bottom - y < self.gap {
                break;
            }
            let rest = if n == Part::Image && self.skin.grow { self.stack(p, &names[i + 1..], 0.0, f32::INFINITY, true, hits) + self.gap } else { 0.0 };
            p.dry = dry;
            let h = slot(p, n, self.s, self.skin, self.c, Room { x: self.x, y, w: self.w, h: bottom - y - rest }, self.al, self.card, hits);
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

/// 内容自然要多高（像素，含上下内边距和圆角缩进）：卡多高（fit.rs）全从这里量，图片槽按图的比例（`image_want`）。
/// 圆角按宽封顶（sheet::radius 的另一半按高封顶，高正是要量的，内容装得下的纸不会矮到那一步）。
pub fn natural(p: &mut Painter, s: &NodeStyle, skin: &Skin, c: &Content, width: f32) -> f32 {
    let al = if skin.align == SkinAlign::Center { Align::Center } else { Align::Start };
    let pad = s.padding * p.k;
    let inset = inset((s.radius * p.k).min(width / 2.0));
    let w = width - inset * 2.0;
    let footed = footed(s, skin, c, &[]);
    let names: Vec<Part> = skin.slots.iter().copied().filter(|n| has(c, *n) && !(footed && in_foot(skin, c, *n))).collect();
    // 槽从 0 排起，卡顶在它上面一个"内边距 + 圆角缩进"处（满版的图从卡顶量）。
    let card = Card { rect: [0.0, -(pad + inset), width, 0.0], shape: [0.0, 1.0], missing: false };
    let col = Column { s, skin, c, x: pad, w: w - pad * 2.0, al, gap: gap(pad), card: &card };
    // 页脚那一行占纸底 row 高，比底下的留白高就按它算（同 layout 里内容排到这一行上沿为止）。
    let bottom = if footed { (pad + inset).max(s.foot.row * p.k) } else { pad + inset };
    col.stack(p, &names, 0.0, f32::INFINITY, true, &mut FootHits::default()) + pad + inset + bottom
}

#[cfg(test)]
mod tests {
    use kb_theme::Lod;

    use super::*;
    use crate::{node::NodeView, skins::Sound};

    fn paint_card(kind: &str, title: &str, body: &str, size: [f32; 2], lod: Lod) -> Vec<Prim> {
        let theme = kb_theme::load(&[]).unwrap();
        let look = theme.look(lod, kind, &[], None, None, &[]);
        let mut style = look.style;
        style.size = size;
        let content = Content::parse(title, body, 0);
        let nv = NodeView {
            style: &style,
            skin: look.skin,
            center: [size[0] / 2.0, size[1] / 2.0],
            zoom: 1.0,
            dpr: 1.0,
            content: &content,
            kind_name: "",
            sound: Sound::default(),
            theme: &theme,
            seed: 1,
            editing: false,
            missing: false,
        };
        let mut out = Vec::new();
        nv.paint(&mut out);
        out
    }

    fn body_lines(prims: &[Prim]) -> usize {
        prims
            .iter()
            .filter_map(|p| if let Prim::Text(t) = p { Some(t) } else { None })
            .nth(1)
            .map_or(0, |t| t.text.lines().count())
    }

    /// 改大卡片高度时正文和待办清单多露内容，改小时截在整行上，标签级仍不画正文。
    #[test]
    fn resize_changes_visible_body_and_items() {
        let body = (1..=12).map(|i| format!("第{i}行内容")).collect::<Vec<_>>().join("\n");
        let small = body_lines(&paint_card("note", "早停", &body, [220.0, 140.0], Lod::Card));
        let normal = body_lines(&paint_card("note", "早停", &body, [220.0, 200.0], Lod::Card));
        let tall = body_lines(&paint_card("note", "早停", &body, [220.0, 440.0], Lod::Card));
        assert!(small < normal, "缩矮应显示更少行: small={small}, normal={normal}");
        assert!(tall > normal && tall >= 10, "拉高应突破 4 行显示更多正文: normal={normal}, tall={tall}");
        assert_eq!(body_lines(&paint_card("note", "早停", &body, [220.0, 440.0], Lod::Label)), 0, "标签级不应画正文");

        let todos = (1..=10).map(|i| format!("- [ ] 任务{i}")).collect::<Vec<_>>().join("\n");
        let count_items = |h: f32| {
            paint_card("todo", "清单", &todos, [220.0, h], Lod::Card)
                .into_iter()
                .filter(|p| matches!(p, Prim::Text(t) if t.text.starts_with("任务")))
                .count()
        };
        let todo_normal = count_items(228.0);
        let todo_tall = count_items(460.0);
        assert!(todo_tall > todo_normal && todo_tall >= 8, "拉高待办卡应显示更多项: normal={todo_normal}, tall={todo_tall}");
    }

    /// 缩放卡片时，页脚右侧日期（如 11.27）不应因浮点舍入误差偶发截断成"11.…"闪烁。
    #[test]
    fn footer_date_does_not_ellipsize_across_sizes() {
        let theme = kb_theme::load(&[]).unwrap();
        let look = theme.look(Lod::Card, "photo", &[], None, None, &[]);
        let body = kb_domain::media::line("Recording 2026-11-27 215018.mp4", "");
        let content = Content::parse("卷积网络结构图", &body, 0);
        assert_eq!(content.date, "11.27");
        for i in 0..80 {
            let w = 210.0 + i as f32 * 1.37;
            let zoom = 0.75 + (i % 17) as f32 * 0.043;
            let mut style = look.style.clone();
            style.size = [w, w * 1.1];
            let nv = NodeView {
                style: &style,
                skin: look.skin,
                center: [413.7 + i as f32 * 0.73, 300.0],
                zoom,
                dpr: 1.5,
                content: &content,
                kind_name: "",
                sound: Sound::default(),
                theme: &theme,
                seed: 1,
                editing: false,
                missing: false,
            };
            let mut out = Vec::new();
            let hits = nv.paint(&mut out);
            assert!(hits.play.is_some(), "含视频的卡在白板上应画出播放按钮热区");
            let dates: Vec<&str> = out
                .iter()
                .filter_map(|p| if let Prim::Text(t) = p { Some(t.text.as_str()) } else { None })
                .filter(|t| t.starts_with("11."))
                .collect();
            assert_eq!(dates, vec!["11.27"], "缩放时页脚日期不应被截成省略号 (w={w}, zoom={zoom})");
        }
    }

    /// T5（闪卡底边）与 T7（无正文卡平时默认大标题占满、编辑中回到普通字号缓过去 + 装饰选大标题隐藏正文）。
    #[test]
    fn flash_edge_and_title_fill_behave_as_designed() {
        let theme = kb_theme::load(&[]).unwrap();
        let look = theme.look(Lod::Card, "note", &[], None, None, &[]);
        let mut style = look.style;
        style.size = [220.0, 160.0];
        let mut content = Content::parse("核心概念", "", 0);
        let mut normal_out = Vec::new();
        NodeView { style: &style, skin: look.skin, center: [110.0, 80.0], zoom: 1.0, dpr: 1.0, content: &content, kind_name: "", sound: Sound::default(), theme: &theme, seed: 1, editing: false, missing: false }.paint(&mut normal_out);
        let big_size = normal_out.iter().find_map(|p| if let Prim::Text(t) = p { Some(t.size) } else { None }).unwrap();
        assert!(big_size > style.title.size, "有底纸的无正文卡平时默认走大标题占满: big={big_size}, normal={}", style.title.size);

        // 进入编辑（typing = 1.0）：回退到普通标题字号供输入框无缝贴合。
        let mut edit_style = style.clone();
        edit_style.typing = 1.0;
        let edit_nv = NodeView { style: &edit_style, skin: look.skin, center: [110.0, 80.0], zoom: 1.0, dpr: 1.0, content: &content, kind_name: "", sound: Sound::default(), theme: &theme, seed: 1, editing: true, missing: false };
        let eb = edit_nv.edit_box();
        assert_eq!(eb.title.expect("编辑框给出标题槽").size, style.title.size, "编辑中回到普通标题字号");

        content.flash = true;
        let mut flash_out = Vec::new();
        NodeView { style: &style, skin: look.skin, center: [110.0, 80.0], zoom: 1.0, dpr: 1.0, content: &content, kind_name: "", sound: Sound::default(), theme: &theme, seed: 1, editing: false, missing: false }.paint(&mut flash_out);
        assert!(flash_out.len() > normal_out.len(), "闪卡应在底下多画一层卡边");

        let patch = theme.parse_patch("skin = \"title-fill\"").unwrap();
        let tf_look = theme.look(Lod::Card, "note", &[], Some(&patch), None, &[]);
        let mut tf_style = tf_look.style;
        tf_style.size = [220.0, 160.0];
        let with_body = Content::parse("核心概念", "这段正文只在打开卡片时看", 0);
        let mut tf_out = Vec::new();
        NodeView { style: &tf_style, skin: tf_look.skin, center: [110.0, 80.0], zoom: 1.0, dpr: 1.0, content: &with_body, kind_name: "", sound: Sound::default(), theme: &theme, seed: 1, editing: false, missing: false }.paint(&mut tf_out);
        let texts: Vec<&str> = tf_out.iter().filter_map(|p| if let Prim::Text(t) = p { Some(t.text.as_str()) } else { None }).collect();
        assert!(texts.iter().all(|t| !t.contains("只在打开")), "选了大标题装饰后卡面不应再画正文: {texts:?}");
    }
}
