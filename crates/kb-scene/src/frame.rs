//! 枢纽的形态（design/space.md 规则 1、2、7；样子全在主题 [frame]）：展开的框、收起的纸叠（目录卡）；两者交叉淡入淡出时
//! 目录卡的纸（`peek`）垫在下面。哪一档由 walk.rs 定。
//! 收起和展开占同一块地（space-build.md「框的几何」）：收起的纸叠画满框的矩形，展开时同一个矩形变成框。
//! 名字的字号是屏幕像素，不随缩放。展开的框名字写在左上角边线外面（编辑排版里栏目名的位置）。
//! 收起的纸叠就是这张卡自己的纸（sheet.rs，和卡片同一种纸），纸上是一张索引卡：名字和张数、墨线、封面照（框里有图时）、子项标题一行一个。
//! 整张跟着纸缩放（真的缩小版），只有名字有最小屏幕字号。只画，不判断。
//! 框的样子是合并好的 `Pivot::look`（[frame] → 框皮肤 → 实例覆盖，design/canvas-objects.md），这里不读 `theme.frame`。
//! 底色透明（无背景）时不出纸：展开、收起、远看都只画同一道边线和名字，字直接写在桌面上。

use std::sync::Arc;

use kb_theme::{Collapsed, ColorRef, Frame, FrameStroke, NodeStyle, Pencil, Rgba, TextStyle, Theme};

use crate::{
    doodle,
    draw::{Align, Prim, Rect, Text, centre},
    measure,
    painter::Painter,
    pencil::Pen,
    sheet, surface,
};

/// 画一个枢纽要的东西：屏幕矩形（物理像素）、名字、分支色板、这张卡在卡片级的纸（纸的样子和尺寸）、
/// 整体透明度（展开 / 收起的交叉淡入淡出）。
/// look 单有一个生命周期：它借自每帧的样式缓存，title 的 `'a` 却被闭包类型钉在快照上。
pub struct Pivot<'a, 'l> {
    pub rect: Rect,
    /// 这个框合并好的样子（kb-scene looks.rs 缓存的 Theme::frame_for）。
    pub look: &'l Frame,
    pub name: &'a str,
    pub tint: Option<&'a str>,
    pub paper: &'a NodeStyle,
    /// 收起时索引卡上列的子项标题（框里的顺序）；展开的框不用，给空。
    pub entries: &'a [usize],
    /// 框里有几张（区域名后面的张数；0 不写）。
    pub count: usize,
    /// 子项（entries 里的下标）→ 它的标题：只为画得下的那几行去取，不为整个框建表。
    pub title: &'a dyn Fn(usize) -> &'a str,
    /// 目录卡名字下的封面照（框里第一张图的 src，board.rs 找好）；没有图、展开的框给 None。
    pub cover: Option<&'l Arc<str>>,
    /// 在没摊开的框里（walk.rs `Pick::small`）：名字跟着纸缩，不按 name_min 放大、不往纸外写，小到看不清就不写。
    pub small: bool,
    /// 纸的尺寸单位（一个样式单位多少屏幕像素）：纸边、影子按它，和旁边的卡一致；远到看不清时冻在看得清的那一点（board.rs）。
    pub unit: f32,
    pub opacity: f32,
    pub dpr: f32,
    pub seed: u64,
}

/// 框的底色：写的是区域色（"@tray"）而框没有色板时，取中性的 plain（没选颜色的区域仍是一张纸）。
pub(crate) fn fill(p: &Pivot, theme: &Theme) -> Rgba {
    match (p.tint, &p.look.fill) {
        (None, ColorRef::Slot(_)) => p.look.plain,
        (tint, c) => theme.color(c, tint),
    }
}

/// 底色透明 = 无背景：没有纸，只剩边线和名字。
fn bare(p: &Pivot, theme: &Theme) -> bool {
    fill(p, theme).0[3] <= 0.0
}

/// 展开的框：垫在卡下面的一张大纸（底色、高度、线框、粗栏线都在框的样子里；名字另画，压在框里的卡上面：`tab`）。
/// 高度取 [elev.<f.elev>] 整组（主人 2026-11-26：区域是比卡低一档、微微凸起的平纸，[elev.tray]：两层很淡的落影，
/// 没有内影和亮边；写成凹槽的 elev 也照画），落影和卡一样按纸的尺寸单位缩放，面和控件同一个画法（sheet::under / face）。
pub fn open(out: &mut Vec<Prim>, p: &Pivot, theme: &Theme) {
    let f = p.look;
    if !bare(p, theme) {
        let (r, radius) = (p.rect, (f.radius * p.unit).min((p.rect[2] - p.rect[0]) / 2.0).min((p.rect[3] - p.rect[1]) / 2.0));
        let e = theme.elev.get(&f.elev).cloned().unwrap_or_default();
        for sh in [&e.shadow2, &e.shadow] {
            sheet::under(out, r, radius, sh, p.unit, sh.color.alpha(p.opacity));
        }
        let shape = [radius, sheet::corner(f.corner, radius, r, theme.lod.corner * p.dpr)];
        sheet::face(out, r, shape, fill(p, theme), &e.bevel, &e.well, p.dpr, p.opacity);
        // 材质纹样（白板、黑板、方格纸、横线纸、软木）：样式单位，跟着纸缩放。
        surface::paint(out, r, shape, &f.surface, surface::Ruler { unit: p.unit, origin: [0.0; 2] }, p.dpr, p.opacity);
    }
    edge(out, p, theme);
    // 粗栏线贴着上边线画在框里（线的上沿就是框的上沿，两头不出框），名字压在它上面。
    // 收起时不画它：索引卡名字下的那道（stack.rule）就是这道线。
    if f.rule.width > 0.0 {
        let half = f.rule.width * p.dpr / 2.0;
        line(out, &f.rule, [p.rect[0] + half, p.rect[2] - half], p.rect[1] + half, p);
    }
}

/// 框的边线：展开的框、无背景收起的目录卡画的是同一道（"只有边线"的区域：区域色深一档，往框里收半个线宽）。
fn edge(out: &mut Vec<Prim>, p: &Pivot, theme: &Theme) {
    let f = p.look;
    let width = f.stroke.width * p.dpr;
    if width <= 0.0 {
        return;
    }
    // hand = false：框线不抖不出头（纸边是裁出来的）；仍走 Pen 这一个边框入口。
    let still = Pencil { jitter: 0.0, width_var: 0.0, overshoot: 0.0, ..theme.pencil };
    let color = theme.color(&f.stroke.color, p.tint.or(theme.global.tint.as_deref()));
    let pen = Pen { pencil: if f.hand { &theme.pencil } else { &still }, color: color.alpha(p.opacity), width, dpr: p.dpr, seed: p.seed };
    let h = width / 2.0;
    let r = p.rect;
    pen.border(out, [r[0] + h, r[1] + h, r[2] - h, r[3] - h], (f.radius * p.unit - h).max(0.0), p.dpr, false, f.dash);
}

/// 区域名（样张 j）：写在框上边外面，字的底边离上边 tab.pad[1]；前面一枚区域实色的小签，后面淡墨的张数，同一条中线。
/// 跟着白板缩放（世界单位），但名字不小于 stack.name_min 屏幕像素；不比框宽（压不到旁边的纸），写不下截成"…"。
/// 没有区域色的框不出小签。底下垫一块 tab.back（桌面色，样张 j）：放大了的名字压到线、旁边的卡上时还读得出；
/// 平时它落在桌面上，看不出来，所以不分档、一直垫。
/// 返回名字这一行占的屏幕矩形（小签 + 名字 + 张数；写不下名字时只有小签那一段）：点区域名的命中范围（hit.rs `name_at`）。
pub fn tab(out: &mut Vec<Prim>, p: &Pivot, theme: &Theme) -> Rect {
    let (l, t, c) = (&p.look.label, &p.look.tab, &p.look.count);
    let k = p.unit.max(p.look.stack.name_min * p.dpr / l.size);
    let lh = l.line(k);
    let top = p.rect[1] - t.pad[1] * k - lh;
    let left = p.rect[0] + t.pad[0] * k;
    let gap = t.gap * k;
    let chip = p.tint.map(|tint| {
        let color = theme.color(&ColorRef::Slot(kb_theme::Slot("solid")), Some(tint));
        let [w, h] = t.chip.map(|v| v * k);
        let y = top + (lh - h) / 2.0;
        Prim::Fill { rect: [left, y, left + w, y + h], radius: h / 3.0, corner: 1.0, color: color.alpha(p.opacity) }
    });
    // 挑过封面线图的框，名字前再放一枚同一张线图（展开时唯一看得见封面选择的地方；没挑不画）。
    // 皮肤自带记号（演示板的星芒）占同一个位置、用自己的线色。
    let glyph = match &p.look.mark {
        Some(m) => theme.doodle.get(&m.glyph).map(|g| (g, m.color)),
        None => p.look.glyph.as_deref().and_then(|n| theme.doodle.get(n)).map(|g| (g, theme.color(&p.look.cover.glyph_color, p.tint.or(theme.global.tint.as_deref())))),
    };
    let mut x = left + chip.as_ref().map_or(0.0, |_| t.chip[0] * k + gap);
    let gx = x;
    if glyph.is_some() {
        x += t.glyph * k + gap;
    }
    let count = (p.count > 0).then(|| p.count.to_string());
    let cw = count.as_deref().map_or(0.0, |n| measure::width(n, c.size, c.tracking) * k + gap);
    let w = p.rect[2] - x - cw;
    if w < measure::width("字…", l.size, l.tracking) * k {
        return [p.rect[0], top, x, top + lh];
    }
    let (name, fade) = theme.shown_title(p.name);
    let rows = measure::wrap(name, l.size, l.tracking, w / k, 1);
    let nw = rows.first().map_or(0.0, |r| measure::width(r, l.size, l.tracking)) * k;
    let [bx, by] = t.back_pad.map(|v| v * k);
    out.push(Prim::Fill { rect: [left - bx, top - by, x + nw + cw + bx, top + lh + by], radius: t.back_radius * k, corner: 1.0, color: t.back.alpha(p.opacity) });
    out.extend(chip);
    if let Some((g, ink)) = glyph {
        let size = t.glyph * k;
        let ink = ink.alpha(p.opacity);
        doodle::paint(out, g, [gx, top + (lh - size) / 2.0], size, &doodle::Ink { ink, paper: [0.0; 4], tint: None, width: p.look.cover.glyph * p.dpr });
    }
    text(out, rows, l, p.opacity * fade, [x, top], k);
    if let Some(n) = count {
        // 张数和名字同一条底线：两种字的字身底边对齐。
        let cy = top + (l.size * (l.line_height + 1.0) - c.size * (c.line_height + 1.0)) * k / 2.0;
        text(out, vec![n], c, p.opacity, [x + nw + gap, cy], k);
    }
    [p.rect[0], top, x + nw + cw, top + lh]
}

/// 画纸、纸纹用的画笔：尺寸单位是纸的单位，锚在框中心。
fn painter<'a>(out: &'a mut Vec<Prim>, p: &Pivot, theme: &'a Theme) -> Painter<'a> {
    Painter::new(out, theme, p.unit, p.dpr, p.seed, p.opacity, centre(p.rect))
}

/// 收起的纸叠：B 是这张卡的纸盖满框的位置、后面压着几张整张的纸，各自歪着、错开一点；A 只有纸。
/// 纸上是一张索引卡（名字和张数、墨线、子项标题、"还有 N 张"），跟着纸一起缩放。
/// 纸上的字和纸画在同一层（out）：悬停时纸叠挪到上层，字跟着走，不被留在下面。
/// 无背景的框收起时也不出纸：只画和展开时同一道边线，索引卡的字直接写在桌面上，后面不叠纸、不画影子。
pub fn closed(out: &mut Vec<Prim>, p: &Pivot, theme: &Theme) {
    peek(out, p, theme);
    index_card(out, p, theme);
}

/// 只写纸上的索引卡，不画纸：目录卡和摊开之间过渡时纸由 `peek` 画（board.rs），这里只淡入淡出纸上的目录。
pub fn index_card(out: &mut Vec<Prim>, p: &Pivot, theme: &Theme) {
    let r = p.rect;
    // 纸上是一张索引卡，整张一起跟着纸缩放（真的缩小版），所以缩放时每样东西的位置都是连续的、不搬家：
    // 放得下几行就写几行，放不下的从下往上丢。名字不小于 name_min 屏幕像素：远看也读得出结构。
    // 比例 k 按纸本身：这张纸此刻比卡片级的纸（paper.size）大小几倍——框在世界里比卡大，但收起后这张纸就是一张卡。
    let k = ((r[2] - r[0]) / p.paper.size[0]).min((r[3] - r[1]) / p.paper.size[1]);
    index(out, p, theme, k, p.look.stack.pad * k);
}

/// 目录卡的纸（同一叠），纸上不写目录：框在目录卡和摊开之间交叉淡入淡出时垫在下面，目录由 `index_card` 写在上面。
/// 无背景时只有同一道边线。
pub fn peek(out: &mut Vec<Prim>, p: &Pivot, theme: &Theme) {
    let s = &p.look.stack;
    let r = p.rect;
    if bare(p, theme) {
        edge(out, p, theme);
        return;
    }
    let mut pen = painter(out, p, theme);
    if p.look.collapsed == Collapsed::Stack {
        // 后面的纸整张都在，各自歪着、错开一点：像桌上真放着的一小叠纸（样张那两张）。错开按纸的尺寸单位，跟着纸缩放。
        // 最下面的先画。
        let back = theme.color(&s.back, p.tint);
        for (turn, [dx, dy]) in s.turns.iter().zip(&s.offsets).rev() {
            let (dx, dy) = (dx * p.unit, dy * p.unit);
            let rect = [r[0] + dx, r[1] + dy, r[2] + dx, r[3] + dy];
            pen.out.push(Prim::Turn { center: [(rect[0] + rect[2]) / 2.0, (rect[1] + rect[3]) / 2.0], angle: turn.to_radians() });
            sheet::paint(&mut pen, rect, p.paper, back);
            pen.out.push(Prim::Unturn);
        }
    }
    // 文件夹的页签垫在最上面那张纸下面，只露出顶上一截。
    let [tx, tw, th] = s.tab.map(|v| v * p.unit);
    if tw > 0.0 && th > 0.0 {
        let color = theme.color(&s.tab_color, p.tint.or(theme.global.tint.as_deref()));
        pen.out.push(Prim::Fill { rect: [r[0] + tx, r[1] - th, r[0] + tx + tw, r[1] + th], radius: th, corner: 1.0, color: color.alpha(p.opacity) });
    }
    sheet::paint(&mut pen, r, p.paper, p.paper.fill);
}

/// 索引卡：名字和右边的张数、一条墨线、子项标题一行一个（行下一条细线），放不下的最后一行是"还有 N 张"。
/// k 是样式单位到屏幕像素，pad 是内边距（屏幕像素）。子项的字小到 stack.tiny 就不写，张数小到同样的字号也不写
/// （一团灰点、一片灰线只是噪点；远看认路靠名字、封面和区域色）。
fn index(out: &mut Vec<Prim>, p: &Pivot, theme: &Theme, k: f32, pad: f32) {
    let s = &p.look.stack;
    let (t, e, m, c) = (&s.name, &s.entry, &s.more, &s.count);
    let r = p.rect;
    let (x, w, bottom) = (r[0] + pad, r[2] - r[0] - pad * 2.0, r[3] - pad);
    // 封面照（样张 j 的文件夹）：框里有图就满版铺在纸的上部，裁进纸的圆角和角形；名字和目录接在它下面。纸矮到一半放不下就不放。
    // 图走和照片卡同一个 Prim::Image（后台解码、同一份缓存，界面线程不解）；没解好时是 photo_fill 的空图位。
    let mut head = r[1];
    if let Some(src) = p.cover.filter(|_| s.photo > 0.0) {
        let ph = (r[2] - r[0]) * s.photo;
        if ph < (r[3] - r[1]) / 2.0 {
            let radius = sheet::radius(p.paper, p.unit, r);
            let corner = sheet::corner(p.paper.corner, radius, r, theme.lod.corner * p.dpr);
            let rect = [r[0], r[1], r[2], r[1] + ph];
            out.push(Prim::Clip { rect: r, radius, corner });
            out.push(Prim::Fill { rect, radius: 0.0, corner: 1.0, color: s.photo_fill.alpha(p.opacity) });
            out.push(Prim::Image { rect, src: src.clone(), alpha: p.opacity });
            out.push(Prim::Unclip);
            head += ph;
        }
    }
    let total = p.entries.len();
    let legible = e.size * k / p.dpr >= s.tiny;
    // 张数写在名字右边：名字折行时让出它的宽和一个字的空。它的字比条目小，按它自己的字号判断看不看得清。
    let mut count = (c.size * k / p.dpr >= s.tiny).then(|| s.count_text.replace("{}", &total.to_string()));
    let cw = count.as_deref().map_or(0.0, |n| (measure::width(n, c.size, c.tracking) + c.size) * k);
    // 名字：比例 k 下的名字字号，不小于 name_min；纸里折不下时整个写成一行（从同一个左上角往右写出纸边，像地图上的地名），
    // 不截成"英…"；这时名字已经越过张数的位置，张数不写。
    // 没摊开的框里（small）名字和子项一样只跟着纸：不放大、截在纸里，小到 tiny 就不写。
    let kn = if p.small { k } else { k.max(s.name_min * p.dpr / t.size) };
    let n = (((bottom - head - pad) / (t.line(kn))).floor() as usize).clamp(1, t.max_lines.max(1.0) as usize);
    let (name, fade) = theme.shown_title(p.name);
    let mut rows = measure::wrap(name, t.size, t.tracking, (w - cw).max(0.0) / kn, n);
    if !p.small && rows.last().is_some_and(|l| l.ends_with('…')) && !name.ends_with('…') {
        (rows, count) = (vec![name.to_string()], None);
    }
    let top = head + pad;
    let lh = t.line(kn);
    // 选了封面线图的框在收起态也把线图画在名字前面，和展开态的 tab 保持一致。
    let glyph = p.look.glyph.as_deref().and_then(|n| theme.doodle.get(n)).map(|g| (g, theme.color(&p.look.cover.glyph_color, p.tint.or(theme.global.tint.as_deref()))));
    let mut name_x = x;
    if let Some((g, ink)) = glyph
        && !(p.small && t.size * kn / p.dpr < s.tiny)
    {
        let size = p.look.tab.glyph * kn;
        let gap = p.look.tab.gap * kn;
        let ink = ink.alpha(p.opacity);
        doodle::paint(out, g, [x, top + (lh - size) / 2.0], size, &doodle::Ink { ink, paper: [0.0; 4], tint: None, width: p.look.cover.glyph * p.dpr });
        name_x += size + gap;
    }
    let mut y = top + rows.len() as f32 * lh;
    if !(p.small && t.size * kn / p.dpr < s.tiny) {
        text(out, rows, t, p.opacity * fade, [name_x, top], kn);
    }
    // 张数和名字第一行同一底线：两种字的字身底边对齐（行高里多出的一半在字身上下各一份）。
    if let Some(n) = count {
        let base = top + t.size * (t.line_height + 1.0) * kn / 2.0;
        let cy = base - c.size * (c.line_height + 1.0) * k / 2.0;
        let nw = measure::width(&n, c.size, c.tracking) * k;
        text(out, vec![n], c, p.opacity, [r[2] - pad - nw, cy], k);
    }
    // 墨线（stack.rule，宽 0 = 没有：样张 j 的文件夹没有）：几何线，屏幕像素宽（远近一样粗）。
    let gap = s.rule_gap * k;
    if !legible || y + gap * 2.0 > bottom {
        return;
    }
    if s.rule.width > 0.0 {
        y += gap;
        line(out, &s.rule, [x, x + w], y, p);
    }
    y += gap;
    // 子项：一行一个，放得下几行就几行；放不下时最后一行让给"还有 N 张"。
    let row = e.line(k);
    let fit = ((bottom - y) / row).floor().max(0.0) as usize;
    let shown = if total <= fit { total } else { fit.saturating_sub(1) };
    for &i in &p.entries[..shown] {
        let (entry, fade) = theme.shown_title((p.title)(i));
        put(out, &format!("{}{}", s.bullet, entry), e, [x, y], w, k, p.opacity * fade);
        y += row;
        if s.sep.width > 0.0 {
            line(out, &s.sep, [x, x + w], y, p);
        }
    }
    if shown < total && fit > 0 {
        let more = s.more_text.replace("{}", &(total - shown).to_string());
        let mw = measure::width(&more, m.size, m.tracking) * k;
        put(out, &more, m, [r[2] - pad - mw.min(w), y], w, k, p.opacity);
    }
}

/// 纸上一条横的几何线（墨线、细分隔线）：从 xs[0] 到 xs[1]，高 y，宽是屏幕像素。
fn line(out: &mut Vec<Prim>, st: &FrameStroke, xs: [f32; 2], y: f32, p: &Pivot) {
    out.push(Prim::Line { points: vec![[xs[0], y], [xs[1], y]], color: st.color.alpha(p.opacity), width: st.width * p.dpr });
}

/// 一行字：截断到 w 宽加省略号。
#[allow(clippy::too_many_arguments)]
fn put(out: &mut Vec<Prim>, s: &str, t: &TextStyle, origin: [f32; 2], w: f32, k: f32, opacity: f32) {
    text(out, measure::wrap(s, t.size, t.tracking, w / k, 1), t, opacity, origin, k);
}

/// 折好的几行字（屏幕像素）。折行、截断加省略号都由调用方用 measure::wrap 做好（和卡片同一条规则）。
/// scale：字样式的一个单位多少屏幕像素（dpr；纸叠的名字再乘它跟着纸缩的比例）。
/// 行已经折好、截好，渲染器不再折：不给宽度上限（无穷）。给的话宽度随缩放每帧差一点浮点误差，
/// 渲染器的排版缓存（按宽度分）就每帧都不中，进框、缩放时每帧重排上百段字。
pub(crate) fn text(out: &mut Vec<Prim>, rows: Vec<String>, t: &TextStyle, opacity: f32, origin: [f32; 2], scale: f32) {
    out.push(Prim::Text(Text {
        text: rows.join("
"),
        font: t.font.0.to_string(),
        origin,
        size: t.size,
        weight: t.weight,
        line_height: t.line_height,
        max_width: f32::INFINITY,
        max_lines: rows.len() as u32,
        align: Align::Start,
        color: t.color.alpha(t.opacity * opacity),
        scale,
        stroke: t.stroke,
        tracking: t.tracking,
        spans: Vec::new(),
    }));
}
