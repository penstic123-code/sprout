//! 枢纽的形态（design/space.md 规则 1、2、7；样子全在主题 [frame]）：展开的框、收起的纸叠（目录卡）；两者交叉淡入淡出时
//! 目录卡的纸（`peek`）垫在下面。哪一档由 walk.rs 定。
//! 收起和展开占同一块地（space-build.md「框的几何」）：收起的纸叠画满框的矩形，展开时同一个矩形变成框。
//! 名字的字号是屏幕像素，不随缩放。展开的框名字写在左上角边线外面（编辑排版里栏目名的位置）。
//! 收起的纸叠就是这张卡自己的纸（sheet.rs，和卡片同一种纸），纸上是一张索引卡：名字和张数、墨线、封面照（框里有图时）、子项标题一行一个。
//! 整张跟着纸缩放（真的缩小版），只有名字有最小屏幕字号。只画，不判断。
//! 框的样子是合并好的 `Pivot::look`（[frame] → 框皮肤 → 实例覆盖，design/canvas-objects.md），这里不读 `theme.frame`。
//! 底色透明（无背景）时不出纸：展开、收起、远看都只画同一道边线和名字，字直接写在桌面上。

use std::sync::Arc;

use kb_domain::Id;
use kb_theme::{ColorRef, Frame, FrameStroke, NodeStyle, Pencil, Rgba, TextStyle, Theme};

use crate::{
    doodle,
    draw::{Align, Prim, Rect, Text, centre},
    glance, measure,
    painter::Painter,
    pencil::Pen,
    sheet, surface,
};

/// 画一个枢纽要的东西：屏幕矩形（物理像素）、名字、分支色板、这张卡在卡片级的纸（纸的样子和尺寸）、
/// 整体透明度（展开 / 收起的交叉淡入淡出）。
/// look 单有一个生命周期：它借自每帧的样式缓存，title 的 `'a` 却被闭包类型钉在快照上。
pub struct Pivot<'a, 'l> {
    pub id: Id,
    pub rect: Rect,
    /// 这个框合并好的样子（kb-scene looks.rs 缓存的 Theme::frame_for）。
    pub look: &'l Frame,
    pub name: &'a str,
    pub tint: Option<&'a str>,
    pub hl_tint: Option<&'a str>,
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
    let color = f.resolve_stroke(p.tint, theme);
    let pen = Pen { pencil: if f.hand { &theme.pencil } else { &still }, color: color.alpha(p.opacity), width, dpr: p.dpr, seed: p.seed };
    let h = width / 2.0;
    let r = p.rect;
    pen.border(out, [r[0] + h, r[1] + h, r[2] - h, r[3] - h], (f.radius * p.unit - h).max(0.0), p.dpr, false, f.dash);
}

/// 只测名字签的屏幕矩形（不生成任何图元），供展开白板防叠让位使用，避免每帧画两遍 `tab`。
pub fn tab_rect(p: &Pivot, theme: &Theme) -> Rect {
    let (l, t, c) = (&p.look.label, &p.look.tab, &p.look.count);
    let k = p.unit.max(p.look.stack.name_min * p.dpr / l.size);
    let lh = l.line(k);
    let top = p.rect[1] - t.pad[1] * k - lh;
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
        return [p.rect[0], top, x, top + lh];
    }
    let (name, _) = theme.shown_title(p.name);
    let rows = measure::wrap(name, l.size, l.tracking, w / k, 1);
    let nw = rows.first().map_or(0.0, |r| measure::width(r, l.size, l.tracking)) * k;
    [p.rect[0], top, x + nw + cw, top + lh]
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

/// 画纸、纸纹用的画笔：尺寸单位是纸的单位，锚在框中心。
fn painter<'a>(out: &'a mut Vec<Prim>, p: &Pivot, theme: &'a Theme) -> Painter<'a> {
    Painter::new(out, theme, p.unit, p.dpr, p.seed, p.opacity, centre(p.rect))
}

/// 收起的白板略缩图：复刻卡片纸面（`peek`）+ 复用卡片 `glance::paint`（卡片字体、字重、标题装饰与封面图排版，无数字角标）。
pub fn closed(out: &mut Vec<Prim>, p: &Pivot, theme: &Theme, titles: &mut glance::Titles) {
    peek(out, p, theme);
    index_card(out, p, theme, titles);
}

/// 只画封面图和大标题，不画底纸（供展开/收起过渡时纸面已由 `peek` 绘制的场景复用）。
/// 完全复用卡片 `glance::paint`：有封面图时上图（cover.top）+ 下方居中大字标题；
/// 标题装饰完全由白板的 `cover_mode` 决定（`"mark"` 荧光笔 / `"line"` 下划线 / 默认无装饰），不再受旧 `node.kind` 影响。
pub fn index_card(out: &mut Vec<Prim>, p: &Pivot, theme: &Theme, titles: &mut glance::Titles) {
    let r = p.rect;
    let (w, h) = (r[2] - r[0], r[3] - r[1]);
    if w <= 0.0 || h <= 0.0 {
        return;
    }
    let k = (w / p.paper.size[0]).min(h / p.paper.size[1]);
    if k <= 0.0 {
        return;
    }
    let radius = sheet::radius(p.paper, p.unit, r);
    let corner = sheet::corner(p.paper.corner, radius, r, theme.lod.corner * p.dpr);
    let mut style = *p.paper;
    let heading_name = match p.look.cover_mode.as_deref() {
        Some("mark") => "mark",
        Some("line") => "line",
        _ => "none",
    };
    let valid_tint = p.tint.filter(|t| theme.family(t).is_some()).map(String::from);
    let patch = kb_theme::NodePatch { tint: valid_tint, hl_tint: p.hl_tint.map(String::from), heading: Some(heading_name.into()), ..kb_theme::NodePatch::default() };
    style.hl = theme.resolve(std::iter::once(&patch)).hl;
    if let Some(chalk) = p.look.surface.chalk() {
        style.title.color = chalk;
    }
    let mut pen = Painter::new(out, theme, k, p.dpr, p.seed, p.opacity, centre(r));
    let name = p.name.split('·').next().unwrap_or(p.name).trim();
    let face = glance::Face { title: Some((p.id, name)), image: p.cover, todo: None };
    glance::paint(&mut pen, (r, [radius, corner]), r, &style, &face, &theme.lod, titles);
}

/// 统一的单张封面卡底纸：跟随白板原本的背景色与材质（黑板、软木、方格纸、区域淡色等），去掉旧文件夹左上角凸起页签。
/// 无背景（线框 / 无框）时仅画边线。
pub fn peek(out: &mut Vec<Prim>, p: &Pivot, theme: &Theme) {
    let r = p.rect;
    if bare(p, theme) {
        edge(out, p, theme);
        return;
    }
    let mut pen = painter(out, p, theme);
    sheet::paint(&mut pen, r, p.paper, fill(p, theme));
    let radius = sheet::radius(p.paper, p.unit, r);
    let shape = [radius, sheet::corner(p.paper.corner, radius, r, theme.lod.corner * p.dpr)];
    surface::paint(out, r, shape, &p.look.surface, surface::Ruler { unit: p.unit, origin: [0.0; 2] }, p.dpr, p.opacity);
    edge(out, p, theme);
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
