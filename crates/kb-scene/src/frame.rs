//! 枢纽的两种形态（design/space.md 规则 1、2、7；样子全在主题 [frame]）：展开的框、收起的卡。
//! 收起和展开占同一块地（space-build.md「框的几何」）：收起的卡画满框的矩形，展开时同一个矩形变成框。
//! 名字的字号是屏幕像素，不随缩放；框的名字写在左上角边线上（像文件夹的页签）。
//! 收起的卡一定有名字：纸里写得下就写在纸里，写不下就写在纸的下边外面。只画，不判断。

use kb_theme::{Collapsed, Pencil, TextStyle, Theme};

use crate::{
    draw::{Align, Color, Prim, Rect, Text},
    measure, path,
    pencil::Pen,
};

/// 画一个枢纽要的东西：屏幕矩形（物理像素）、名字、里面有几样、分支色板、整体透明度（展开 / 收起的交叉淡入淡出）。
pub struct Pivot<'a> {
    pub rect: Rect,
    pub name: &'a str,
    pub count: usize,
    pub tint: Option<&'a str>,
    pub opacity: f32,
    pub dpr: f32,
    pub seed: u64,
}

fn fade(c: [f32; 4], k: f32) -> Color {
    [c[0], c[1], c[2], c[3] * k]
}

/// 展开的框：一张更大的纸（底色、线框都在主题 [frame]；名字另画，压在框里的卡上面：`tab`）。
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

/// 框的名字写在左上角的上边线上，垫一块 [frame] tab 的底。
pub fn tab(out: &mut Vec<Prim>, p: &Pivot, theme: &Theme) {
    label(out, p, theme, p.rect[1]);
}

/// 一行名字垫一块 tab 的底，竖直居中在 y（屏幕像素），左边对齐矩形左边往里一个圆角。
fn label(out: &mut Vec<Prim>, p: &Pivot, theme: &Theme, y: f32) {
    let (l, t) = (&theme.frame.label, &theme.frame.tab);
    let (px, py) = (t.pad[0] * p.dpr, t.pad[1] * p.dpr);
    let h = l.size * l.line_height * p.dpr + py * 2.0;
    let w = measure::width(p.name, l.size) * p.dpr + px * 2.0;
    let x0 = p.rect[0] + theme.frame.radius * p.dpr;
    let r = [x0, y - h / 2.0, x0 + w, y + h / 2.0];
    out.push(Prim::Fill { rect: r, radius: theme.frame.radius * p.dpr, color: fade(theme.color(&t.fill, p.tint).0, p.opacity) });
    text(out, p.name, l, p.opacity, [r[0] + px, r[1] + py], w, 1, p.dpr);
}

/// 收起的卡：B 是一张纸盖满框的位置、后面叠着几张往右上错开的纸；A 只有纸。名字、数量写在纸上，写不下名字就写在纸下面。
/// names：写在纸外面的名字另放一层（压在所有纸上面，不被旁边后画的纸盖住）。
pub fn closed(out: &mut Vec<Prim>, names: &mut Vec<Prim>, p: &Pivot, theme: &Theme) {
    let s = &theme.frame.stack;
    let (radius, d) = (s.radius * p.dpr, s.offset * p.dpr);
    let r = p.rect;
    if theme.frame.collapsed == Collapsed::Stack {
        let back = fade(theme.color(&s.back, p.tint).0, p.opacity);
        for i in (1..=s.backs as u32).rev() {
            let o = d * i as f32;
            out.push(Prim::Fill { rect: [r[0] + o, r[1] - o, r[2] + o, r[3] - o], radius, color: back });
        }
    }
    let sh = &s.shadow;
    out.push(Prim::Shadow { rect: [r[0], r[1] + sh.dy * p.dpr, r[2], r[3] + sh.dy * p.dpr], radius, blur: sh.blur * p.dpr, color: fade(sh.color.0, p.opacity) });
    out.push(Prim::Fill { rect: r, radius, color: fade(s.fill.0, p.opacity) });
    let (l, c) = (&theme.frame.label, &s.count);
    let pad = s.pad * p.dpr;
    let (w, h) = (r[2] - r[0] - pad * 2.0, r[3] - r[1] - pad * 2.0);
    let (line, count_h) = (l.size * l.line_height * p.dpr, c.size * c.line_height * p.dpr);
    // 写得下：名字折成不超过 max_lines 行放得进纸宽、至少一个字宽，且高得下名字一行加数量一行。
    let name_w = measure::width(p.name, l.size) * p.dpr;
    if w >= l.size * p.dpr && w * l.max_lines.max(1.0) >= name_w && h >= line + count_h {
        let lines = ((h - count_h) / line).clamp(1.0, l.max_lines.max(1.0)) as u32;
        text(out, p.name, l, p.opacity, [r[0] + pad, r[1] + pad], w, lines, p.dpr);
        let n = p.count.to_string();
        text(out, &n, c, p.opacity, [r[2] - pad - measure::width(&n, c.size) * p.dpr, r[3] - pad - count_h], w, 1, p.dpr);
    } else {
        // 写不下：名字写在纸的下边外面（上边线留给所在框的名字，贴着框角的卡不会和它撞）。
        let h = l.size * l.line_height * p.dpr + theme.frame.tab.pad[1] * p.dpr * 2.0;
        label(names, p, theme, r[3] + h / 2.0);
    }
}

#[allow(clippy::too_many_arguments)]
fn text(out: &mut Vec<Prim>, s: &str, t: &TextStyle, opacity: f32, origin: [f32; 2], max_w: f32, lines: u32, dpr: f32) {
    out.push(Prim::Text(Text {
        text: s.to_string(),
        font: t.font.0.to_string(),
        origin,
        size: t.size,
        weight: t.weight,
        line_height: t.line_height,
        max_width: max_w / dpr,
        max_lines: lines,
        align: Align::Start,
        color: fade(t.color.0, t.opacity * opacity),
        scale: dpr,
    }));
}
