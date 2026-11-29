//! 区域的样子（design/map.md R2、R4；样子全在主题 [frame]）：底板（`open`）和名字（`tab`）。收起的框也是这两样，只是不画里面的卡。
//! 名字写在框里左上角，字号分级分档（`name_k`）。只画，不判断画不画（walk.rs）。
//! 框的样子是合并好的 `Pivot::look`（[frame] → 框皮肤 → 实例覆盖，design/canvas-objects.md），画法里不读 `theme.frame`。
//! 底色透明（无背景）时不出纸：只画一道边线和名字，字直接写在桌面上。

use kb_domain::Id;
use kb_theme::{ColorRef, Frame, FrameStroke, Pencil, Rgba, TextStyle, Theme};

use crate::{
    doodle,
    draw::{Align, Prim, Rect, Text},
    measure,
    pencil::Pen,
    sheet, surface,
};

/// 画一个区域要的东西：屏幕矩形（物理像素）、名字、分支色板、整体透明度。
/// look 单有一个生命周期：它借自每帧的样式缓存，name 的 `'a` 借自快照。
pub struct Pivot<'a, 'l> {
    pub id: Id,
    pub rect: Rect,
    /// 这个框合并好的样子（kb-scene looks.rs 缓存的 Theme::frame_for）。
    pub look: &'l Frame,
    pub name: &'a str,
    pub tint: Option<&'a str>,
    /// 框里有几张（区域名后面的张数；0 不写）。
    pub count: usize,
    /// 纸的尺寸单位（一个样式单位多少屏幕像素）：纸边、影子按它，和旁边的卡一致；远到看不清时冻在看得清的那一点（board.rs）。
    pub unit: f32,
    /// 名字的比例（`name_k`）。
    pub name_k: f32,
    /// 外面套着几层框：底色逐层深一档（[frame] deepen）。
    pub deep: u32,
    pub opacity: f32,
    pub dpr: f32,
    pub seed: u64,
}

/// 框的底色：走 Frame::resolve_fill（自带色档只认档名；区域色槽在无色板时取 plain）。
pub(crate) fn fill_of(look: &Frame, tint: Option<&str>, theme: &Theme) -> Rgba {
    look.resolve_fill(tint, theme)
}

pub(crate) fn fill(p: &Pivot, theme: &Theme) -> Rgba {
    fill_of(p.look, p.tint, theme)
}

/// 标题签前的小色块：仅对支持区域调色板的框（托盘 / 线框 / 方格 / 横线）且选了有效色板时显示，固定材质和黑板色档不出彩色小签。
fn chip_tint<'a>(p: &'a Pivot, theme: &Theme) -> Option<&'a str> {
    (p.look.color_mode() == kb_theme::FrameColor::Palette).then_some(p.tint).flatten().filter(|t| theme.family(t).is_some())
}

/// 底色透明 = 无背景：没有纸，只剩边线和名字。
fn bare(p: &Pivot, theme: &Theme) -> bool {
    fill(p, theme).0[3] <= 0.0
}

/// 区域的底板：垫在卡下面的一张大纸（底色、高度、线框、粗栏线都在框的样子里；名字另画，压在框里的卡上面：`tab`）。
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
        let tone = fill(p, theme);
        let [r0, g0, b0, _] = f.label.color.0;
        let ink = kb_theme::Rgba([r0, g0, b0, tone.0[3]]);
        let tone = kb_motion::ease::lerp(&tone, &ink, (f.deepen * p.deep as f32).min(1.0));
        sheet::face(out, r, shape, tone, &e.bevel, &e.well, p.dpr, p.opacity);
        // 材质纹样（白板、黑板、方格纸、横线纸、软木）：样式单位，跟着纸缩放。
        surface::paint(out, r, shape, &f.surface, surface::Ruler { unit: p.unit, origin: [0.0; 2] }, p.dpr, p.opacity);
    }
    edge(out, p, theme);
    // 粗栏线贴着上边线画在框里（线的上沿就是框的上沿，两头不出框），名字压在它上面。
    if f.rule.width > 0.0 {
        let half = f.rule.width * p.dpr / 2.0;
        line(out, &f.rule, [p.rect[0] + half, p.rect[2] - half], p.rect[1] + half, p);
    }
}

/// 框的边线（"只有边线"的区域：区域色深一档，往框里收半个线宽）。
fn edge(out: &mut Vec<Prim>, p: &Pivot, theme: &Theme) {
    let f = p.look;
    let width = f.stroke.width * p.dpr;
    if width <= 0.0 {
        return;
    }
    // hand = false：框线不抖不出头（纸边是裁出来的）；仍走 Pen 这一个边框入口。
    let still = Pencil { jitter: 0.0, width_var: 0.0, overshoot: 0.0, ..theme.pencil };
    let color = f.resolve_stroke(p.tint, theme);
    let pen = Pen { pencil: if f.hand { &theme.pencil } else { &still }, color: color.alpha(p.opacity), width, dpr: p.dpr, seed: p.seed };
    let h = width / 2.0;
    let r = p.rect;
    pen.border(out, [r[0] + h, r[1] + h, r[2] - h, r[3] - h], (f.radius * p.unit - h).max(0.0), p.dpr, false, f.dash);
}

/// 区域名的比例（一个样式单位多少屏幕像素）。paper = 框跟着缩放的单位（缩放 × 所在层比例 × dpr），rank 定级，
/// rel = 缩放是当前字号档起点的几倍（walk.rs `names`）。两项都和缩放成正比，所以一档之内版面整体缩放、不重排。
pub fn name_k(look: &Frame, paper: f32, rank: u32, rel: f32, dpr: f32) -> f32 {
    let i = (rank as usize).min(look.name.px.len() - 1);
    (paper * look.name.world[i]).max(look.name.px[i] * dpr / look.label.size * rel)
}

/// 只测名字签的屏幕矩形（不生成任何图元），供展开白板防叠让位使用，避免每帧画两遍 `tab`。
pub fn tab_rect(p: &Pivot, theme: &Theme) -> Rect {
    let (l, t, c) = (&p.look.label, &p.look.tab, &p.look.count);
    let k = p.name_k;
    let lh = l.line(k);
    let top = p.rect[1] + t.pad[1] * k;
    let left = p.rect[0] + t.pad[0] * k;
    let gap = t.gap * k;
    let mut x = left + if chip_tint(p, theme).is_some() { t.chip[0] * k + gap } else { 0.0 };
    if p.look.mark.as_ref().is_some_and(|m| theme.doodle.contains_key(&m.glyph)) {
        x += t.glyph * k + gap;
    }
    let count = (p.count > 0).then(|| p.count.to_string());
    let cw = count.as_deref().map_or(0.0, |n| measure::width(n, c.size, c.tracking) * k + gap);
    let w = p.rect[2] - x - cw;
    if w < measure::width("字…", l.size, l.tracking) * k {
        // 名字写不下时只剩记号；连记号都没有就什么也没画，让行里是空矩形（不能让看不见的名字把外层名字顶上去）。
        return if x > left { [p.rect[0], top, x, top + lh] } else { [0.0; 4] };
    }
    let (name, _) = theme.shown_title(p.name);
    let rows = measure::wrap(name, l.size, l.tracking, w / k, 1);
    let nw = rows.first().map_or(0.0, |r| measure::width(r, l.size, l.tracking)) * k;
    [p.rect[0], top, x + nw + cw, top + lh]
}

/// 区域名（样张 j）：写在框里左上角，字顶离上边 tab.pad[1]；前面一枚区域实色的小签，后面淡墨的张数，同一条中线。
/// 字号按 `Pivot::name_k`；不比框宽（压不到旁边的纸），写不下截成"…"。
/// 没有区域色的框不出小签。底下垫一块 tab.back（桌面色，样张 j）：放大了的名字压到线、旁边的卡上时还读得出；
/// 平时它落在桌面上，看不出来，所以不分档、一直垫。
/// 返回名字这一行占的屏幕矩形（小签 + 名字 + 张数；写不下名字时只有小签那一段）：点区域名的命中范围（hit.rs `name_at`）。
pub fn tab(out: &mut Vec<Prim>, p: &Pivot, theme: &Theme) -> Rect {
    let (l, t, c) = (&p.look.label, &p.look.tab, &p.look.count);
    let k = p.name_k;
    let lh = l.line(k);
    let top = p.rect[1] + t.pad[1] * k;
    let left = p.rect[0] + t.pad[0] * k;
    let gap = t.gap * k;
    let chip = chip_tint(p, theme).map(|tint| {
        let color = theme.color(&ColorRef::Slot(kb_theme::Slot("solid")), Some(tint));
        let [w, h] = t.chip.map(|v| v * k);
        let y = top + (lh - h) / 2.0;
        Prim::Fill { rect: [left, y, left + w, y + h], radius: h / 3.0, corner: 1.0, color: color.alpha(p.opacity) }
    });
    // 皮肤自带记号（演示板的星芒）画在名字前；不再画旧的封面小图标。
    let glyph = p.look.mark.as_ref().and_then(|m| theme.doodle.get(&m.glyph).map(|g| (g, m.color)));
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

/// 纸上一条横的几何线（墨线、细分隔线）：从 xs[0] 到 xs[1]，高 y，宽是屏幕像素。
fn line(out: &mut Vec<Prim>, st: &FrameStroke, xs: [f32; 2], y: f32, p: &Pivot) {
    out.push(Prim::Line { points: vec![[xs[0], y], [xs[1], y]], color: st.color.alpha(p.opacity), width: st.width * p.dpr });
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
