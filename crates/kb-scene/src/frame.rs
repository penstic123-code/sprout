//! 枢纽的两种形态（design/space.md 规则 1、2、7；样子在主题 [frame]）：展开的框、收起的卡。
//! 收起和展开占同一块地（space-build.md「框的几何」）：收起的卡画满框的矩形，展开时同一个矩形变成框。
//! 名字的字号是屏幕像素，不随缩放；框的名字是跨在左上角边线上的一枚标签（像文件夹的页签）。只画，不判断。

use kb_theme::{Collapsed, Pencil, Theme};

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

/// 展开的框：一张更大的纸（底色、细线框都在主题 [frame]）（名字标签另画，压在框里的卡上面：`tab`）。
pub fn open(out: &mut Vec<Prim>, p: &Pivot, theme: &Theme) {
    let f = &theme.frame;
    let radius = f.radius * p.dpr;
    out.push(Prim::Fill { rect: p.rect, radius, color: fade(theme.color(&f.fill, p.tint).0, p.opacity) });
    // 框线不抖、不出头（纸边是裁出来的，不是手画的）：用一支关掉抖动的笔，边框仍走 Pen 这一个入口。
    let still = Pencil { jitter: 0.0, width_var: 0.0, overshoot: 0.0, ..theme.pencil };
    let pen = Pen { pencil: &still, color: fade(f.stroke.color.0, p.opacity), width: f.stroke.width * p.dpr, dpr: p.dpr, seed: p.seed };
    if f.dash[0] + f.dash[1] <= 0.0 {
        pen.border(out, p.rect, radius, p.dpr, false);
    } else {
        pen.line(out, &path::rect(p.rect, radius), p.dpr, f.dash, 0, [p.rect[0], p.rect[1]]);
    }
}

/// 名字标签：跨在框左上角的上边线上；主题给了底色就垫一块（透明就只写字）。
pub fn tab(out: &mut Vec<Prim>, p: &Pivot, theme: &Theme) {
    let l = &theme.frame.label;
    let size = l.size * p.dpr;
    let (pad_x, h) = (size * 0.6, size * 1.5);
    let w = (measure::width(p.name, l.size) * p.dpr + pad_x * 2.0).min((p.rect[2] - p.rect[0]).max(0.0));
    let x0 = p.rect[0] + theme.frame.radius * p.dpr;
    let r = [x0, p.rect[1] - h / 2.0, x0 + w, p.rect[1] + h / 2.0];
    out.push(Prim::Fill { rect: r, radius: theme.frame.radius * p.dpr, color: fade(theme.color(&l.fill, p.tint).0, p.opacity) });
    text(out, p.name, &l.font, l.size, l.color.0, p.opacity, [r[0] + pad_x, r[1] + (h - size) / 2.0], w - pad_x * 2.0, 1, p.dpr);
}

/// 收起的卡：B 是一张纸盖满框的位置、后面叠着几张往右上错开的纸；A 只有纸和名字、数量。
pub fn closed(out: &mut Vec<Prim>, p: &Pivot, theme: &Theme) {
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
    // 名字和数量：放得下才写（纸比两行字还小就只是一张纸）。
    let l = &theme.frame.label;
    let (size, pad) = (l.size * p.dpr, l.size * p.dpr * 0.7);
    let w = r[2] - r[0] - pad * 2.0;
    if w < size * 2.0 || r[3] - r[1] < tall(theme) * p.dpr {
        return;
    }
    let lines = (((r[3] - r[1] - pad * 2.0) / (size * 1.3)) as u32).clamp(1, 2);
    text(out, p.name, &l.font, l.size, s.name_color.0, p.opacity, [r[0] + pad, r[1] + pad], w, lines, p.dpr);
    let n = p.count.to_string();
    let cs = s.count * p.dpr;
    text(out, &n, &l.font, s.count, s.count_color.0, p.opacity, [r[2] - pad - measure::width(&n, s.count) * p.dpr, r[3] - pad - cs], w, 1, p.dpr);
}

/// 收起的卡至少多高（逻辑像素）才写得下名字：里面是框的框按它判断展开（白板）、这里按它决定写不写字，同一个数。
pub fn tall(theme: &Theme) -> f32 {
    theme.frame.label.size * 2.2
}

#[allow(clippy::too_many_arguments)]
fn text(out: &mut Vec<Prim>, s: &str, font: &str, size: f32, color: [f32; 4], opacity: f32, origin: [f32; 2], max_w: f32, lines: u32, dpr: f32) {
    out.push(Prim::Text(Text {
        text: s.to_string(),
        font: font.to_string(),
        origin,
        size,
        weight: 400.0,
        line_height: 1.3,
        max_width: max_w / dpr,
        max_lines: lines,
        align: Align::Start,
        color: fade(color, opacity),
        scale: dpr,
    }));
}
