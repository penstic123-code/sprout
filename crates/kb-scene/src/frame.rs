//! 枢纽的两种形态（design/space.md 规则 1、2、7；样子全在主题 [frame]）：展开的框、收起的纸叠。
//! 收起和展开占同一块地（space-build.md「框的几何」）：收起的纸叠画满框的矩形，展开时同一个矩形变成框。
//! 名字的字号是屏幕像素，不随缩放。展开的框名字写在左上角边线外面（编辑排版里栏目名的位置）。
//! 收起的纸叠就是这张卡自己的纸（sheet.rs，和卡片同一种纸），一定有名字：纸里写得下就写在纸里，写不下就写在纸的下边外面。只画，不判断。

use kb_theme::{Collapsed, NodeStyle, Pencil, TextStyle, Theme};

use crate::{
    draw::{Align, Color, Prim, Rect, Text},
    measure,
    painter::Painter,
    path,
    pencil::Pen,
    sheet,
};

/// 画一个枢纽要的东西：屏幕矩形（物理像素）、名字、里面有几样、分支色板、这张卡在卡片级的样子（纸和标题字）、
/// 整体透明度（展开 / 收起的交叉淡入淡出）。
pub struct Pivot<'a> {
    pub rect: Rect,
    pub name: &'a str,
    pub count: usize,
    pub tint: Option<&'a str>,
    pub paper: &'a NodeStyle,
    /// 纸的尺寸单位（一个样式单位多少屏幕像素）：纸边、影子按它，和旁边的卡一致；远到看不清时冻在看得清的那一点（board.rs）。
    pub unit: f32,
    pub opacity: f32,
    pub dpr: f32,
    pub seed: u64,
}

fn fade(c: [f32; 4], k: f32) -> Color {
    [c[0], c[1], c[2], c[3] * k]
}

/// 展开的框：一张垫在下面的大纸（底色、线框都在主题 [frame]；名字另画，压在框里的卡上面：`tab`）。
pub fn open(out: &mut Vec<Prim>, p: &Pivot, theme: &Theme) {
    let f = &theme.frame;
    let radius = f.radius * p.dpr;
    out.push(Prim::Fill { rect: p.rect, radius, color: fade(theme.color(&f.fill, p.tint).0, p.opacity) });
    // hand = false：框线不抖不出头（纸边是裁出来的）；仍走 Pen 这一个边框入口。
    let still = Pencil { jitter: 0.0, width_var: 0.0, overshoot: 0.0, ..theme.pencil };
    let pencil = if f.hand { &theme.pencil } else { &still };
    let pen = Pen { pencil, color: fade(f.stroke.color.0, p.opacity), width: f.stroke.width * p.dpr, dpr: p.dpr, seed: p.seed };
    if f.dash[0] + f.dash[1] <= 0.0 {
        pen.border(out, p.rect, radius, p.dpr, false);
    } else {
        pen.line(out, &path::rect(p.rect, radius), p.dpr, f.dash, 0, [p.rect[0], p.rect[1]]);
    }
}

/// 框的名字写在左上角、上边线外面：不压线、不垫底，也不压着框里的卡。
pub fn tab(out: &mut Vec<Prim>, p: &Pivot, theme: &Theme) {
    let l = &theme.frame.label;
    outside(out, p, theme, p.rect[1] - (theme.frame.tab.pad[1] + l.size * l.line_height) * p.dpr);
}

/// 一行名字写在纸外（[frame] label 的小号宋体，像栏目名、图注），左边对齐纸的左边往里 tab.pad[0]，不比纸宽（压不到旁边的纸）。
fn outside(out: &mut Vec<Prim>, p: &Pivot, theme: &Theme, top: f32) {
    let x = p.rect[0] + theme.frame.tab.pad[0] * p.dpr;
    caption(out, p, &theme.frame.label, [x, top], p.rect[2] - x);
}

/// 收起的纸叠：B 是这张卡的纸盖满框的位置、后面叠着几张往右上错开、微微歪着的第二种纸；A 只有纸。
/// 名字（卡片级的标题字）、数量写在纸上；写不下就用框名的小号宋体写一行在纸里，纸太矮才写在纸下面。
/// names：写在纸外面的名字另放一层（压在所有纸上面，不被旁边后画的纸盖住）。
pub fn closed(out: &mut Vec<Prim>, names: &mut Vec<Prim>, p: &Pivot, theme: &Theme) {
    let s = &theme.frame.stack;
    let r = p.rect;
    let mut pen = Painter {
        out,
        k: p.unit,
        dpr: p.dpr,
        pencil: &theme.pencil,
        seed: p.seed,
        opacity: p.opacity,
        anchor: [(r[0] + r[2]) / 2.0, (r[1] + r[3]) / 2.0],
        font: &theme.global.font,
        font_mono: &theme.global.font_mono,
        doodles: &theme.doodle,
        dry: false,
    };
    if theme.frame.collapsed == Collapsed::Stack {
        // 错开的距离不超过短边的 spread 倍：小纸叠也是一叠纸，不会被后面的纸挤成几条竖边。
        let short = (r[2] - r[0]).min(r[3] - r[1]);
        let (back, d) = (theme.color(&s.back, p.tint), (s.offset * p.dpr).min(short * s.spread));
        for i in (1..=s.backs as u32).rev() {
            let o = d * i as f32;
            let rect = [r[0] + o, r[1] - o, r[2] + o, r[3] - o];
            // 后面的纸一张往左、一张往右歪卡片级的 tilt：真的一叠纸，不是排齐的色块。
            let sign = if i % 2 == 0 { 1.0 } else { -1.0 };
            pen.out.push(Prim::Turn { center: [(rect[0] + rect[2]) / 2.0, (rect[1] + rect[3]) / 2.0], angle: (p.paper.tilt * sign).to_radians() });
            sheet::paint(&mut pen, rect, p.paper, back, [0.0, 0.0], true);
            pen.out.push(Prim::Unturn);
        }
    }
    sheet::paint(&mut pen, r, p.paper, p.paper.fill, [0.0, 0.0], true);
    let (l, c) = (&p.paper.title, &s.count);
    let pad = s.pad * p.dpr;
    let (w, h) = (r[2] - r[0] - pad * 2.0, r[3] - r[1] - pad * 2.0);
    let (line, count_h) = (l.size * l.line_height * p.dpr, c.size * c.line_height * p.dpr);
    // 写得下：高得下名字一行加数量一行，名字折成纸高放得下的行数（不超过 max_lines）整个放得进纸宽——
    // 多折一行看会不会溢出，折出来的就是要画的。放不全就整个写到纸下面（小号宋体），不在纸里截成"听…"。
    let lines = ((h - count_h) / line).floor().clamp(0.0, l.max_lines.max(1.0)) as usize;
    let rows = (lines >= 1 && w >= l.size * p.dpr).then(|| measure::wrap(p.name, l.size, w / p.dpr, lines + 1)).filter(|rows| rows.len() <= lines);
    if let Some(rows) = rows {
        text(out, rows, l, p.opacity, [r[0] + pad, r[1] + pad], w, p.dpr);
        let n = p.count.to_string();
        let x = r[2] - pad - measure::width(&n, c.size) * p.dpr;
        text(out, vec![n], c, p.opacity, [x, r[3] - pad - count_h], w, p.dpr);
        return;
    }
    // 标题字写不下：用框名的小号宋体写一行在纸里（离纸边 tab.pad），像贴在纸角的小标签——纸叠排得密时，写在纸外会压到下面的邻居。
    // 纸矮得连这一行都放不下（很远的时候，邻居也离得远），才写在纸的下边外面。
    let (t, inset) = (&theme.frame.label, theme.frame.tab.pad[1] * p.dpr);
    if r[3] - r[1] >= t.size * t.line_height * p.dpr + inset * 2.0 {
        caption(out, p, t, [r[0] + inset, r[1] + inset], r[2] - r[0] - inset * 2.0);
    } else {
        outside(names, p, theme, r[3] + inset);
    }
}

/// 一行名字（小号宋体）从 origin 起、不超过 w 宽，太长截断加省略号；窄得连一个字加省略号都放不下就不写（只剩"…"不是名字）。
fn caption(out: &mut Vec<Prim>, p: &Pivot, t: &TextStyle, origin: [f32; 2], w: f32) {
    if w >= measure::width("字…", t.size) * p.dpr {
        text(out, measure::wrap(p.name, t.size, w / p.dpr, 1), t, p.opacity, origin, w, p.dpr);
    }
}

/// 折好的几行字（屏幕像素）。折行、截断加省略号都由调用方用 measure::wrap 做好（和卡片同一条规则）。
fn text(out: &mut Vec<Prim>, rows: Vec<String>, t: &TextStyle, opacity: f32, origin: [f32; 2], max_w: f32, dpr: f32) {
    out.push(Prim::Text(Text {
        text: rows.join("
"),
        font: t.font.0.to_string(),
        origin,
        size: t.size,
        weight: t.weight,
        line_height: t.line_height,
        max_width: max_w / dpr,
        max_lines: rows.len() as u32,
        align: Align::Start,
        color: fade(t.color.0, t.opacity * opacity),
        scale: dpr,
    }));
}
