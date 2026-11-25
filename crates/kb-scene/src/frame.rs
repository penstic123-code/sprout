//! 枢纽的两种形态（design/space.md 规则 1、2、7；样子全在主题 [frame]）：展开的框、收起的纸叠。
//! 收起和展开占同一块地（space-build.md「框的几何」）：收起的纸叠画满框的矩形，展开时同一个矩形变成框。
//! 名字的字号是屏幕像素，不随缩放。展开的框名字写在左上角边线外面（编辑排版里栏目名的位置）。
//! 收起的纸叠就是这张卡自己的纸（sheet.rs，和卡片同一种纸），纸上是一张索引卡：名字和张数、墨线、子项标题一行一个。
//! 整张跟着纸缩放（真的缩小版），只有名字有最小屏幕字号。只画，不判断。

use kb_theme::{Collapsed, FrameStroke, NodeStyle, Pencil, TextStyle, Theme};

use crate::{
    draw::{Align, Color, Prim, Rect, Text},
    measure,
    painter::Painter,
    path,
    pencil::Pen,
    sheet,
};

/// 画一个枢纽要的东西：屏幕矩形（物理像素）、名字、分支色板、这张卡在卡片级的纸（纸的样子和尺寸）、
/// 整体透明度（展开 / 收起的交叉淡入淡出）。
pub struct Pivot<'a> {
    pub rect: Rect,
    pub name: &'a str,
    pub tint: Option<&'a str>,
    pub paper: &'a NodeStyle,
    /// 收起时索引卡上列的子项标题（框里的顺序）；展开的框不用，给空。
    pub entries: &'a [usize],
    /// 子项（entries 里的下标）→ 它的标题：只为画得下的那几行去取，不为整个框建表。
    pub title: &'a dyn Fn(usize) -> &'a str,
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

/// 收起的纸叠：B 是这张卡的纸盖满框的位置、后面压着几张整张的纸，各自歪着、错开一点；A 只有纸。
/// 纸上是一张索引卡（名字和张数、墨线、子项标题、"还有 N 张"），跟着纸一起缩放。
/// 纸上的字和纸画在同一层（out）：悬停时纸叠挪到上层，字跟着走，不被留在下面。
pub fn closed(out: &mut Vec<Prim>, p: &Pivot, theme: &Theme) {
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
        // 后面的纸整张都在，各自歪着、错开一点：像桌上真放着的一小叠纸（样张那两张）。错开按纸的尺寸单位，跟着纸缩放。
        // 后面的纸不铺纸纹：露出来的只是一窄条，纹理挤在窄条里读成碎纸条；干净的纸色、厚度、贴面影已经读得出是纸。
        // 最下面的先画。
        let back = theme.color(&s.back, p.tint);
        for (turn, [dx, dy]) in s.turns.iter().zip(&s.offsets).rev() {
            let (dx, dy) = (dx * p.unit, dy * p.unit);
            let rect = [r[0] + dx, r[1] + dy, r[2] + dx, r[3] + dy];
            pen.out.push(Prim::Turn { center: [(rect[0] + rect[2]) / 2.0, (rect[1] + rect[3]) / 2.0], angle: turn.to_radians() });
            sheet::paint(&mut pen, rect, p.paper, back, false);
            pen.out.push(Prim::Unturn);
        }
    }
    sheet::paint(&mut pen, r, p.paper, p.paper.fill, true);
    // 纸上是一张索引卡，整张一起跟着纸缩放（真的缩小版），所以缩放时每样东西的位置都是连续的、不搬家：
    // 放得下几行就写几行，放不下的从下往上丢。名字不小于 name_min 屏幕像素：远看也读得出结构。
    // 比例按纸本身：这张纸此刻比卡片级的纸（paper.size）大小几倍——框在世界里比卡大，但收起后这张纸就是一张卡。
    let k = ((r[2] - r[0]) / p.paper.size[0]).min((r[3] - r[1]) / p.paper.size[1]);
    index(out, p, theme, k, s.pad * k);
}

/// 索引卡：名字和右边的张数、一条墨线、子项标题一行一个（行下一条细线），放不下的最后一行是"还有 N 张"。
/// k 是样式单位到屏幕像素，pad 是内边距（屏幕像素）。子项的字小到 [lod] tiny 就在原地画成淡墨条（同样的行、同样的长短），
/// 纸不会空着；这时细线不画，张数小到同样的字号也不画（一团灰点、一片灰线只是噪点）。
fn index(out: &mut Vec<Prim>, p: &Pivot, theme: &Theme, k: f32, pad: f32) {
    let s = &theme.frame.stack;
    let (t, e, m, c) = (&s.name, &s.entry, &s.more, &s.count);
    let r = p.rect;
    let (x, w, bottom) = (r[0] + pad, r[2] - r[0] - pad * 2.0, r[3] - pad);
    let total = p.entries.len();
    let bars = e.size * k / p.dpr < s.tiny;
    // 张数写在名字右边：名字折行时让出它的宽和一个字的空。它的字比条目小，按它自己的字号判断看不看得清。
    let mut count = (c.size * k / p.dpr >= s.tiny).then(|| s.count_text.replace("{}", &total.to_string()));
    let cw = count.as_deref().map_or(0.0, |n| (measure::width(n, c.size) + c.size) * k);
    // 名字：比例 k 下的名字字号，不小于 name_min；纸里折不下时整个写成一行（从同一个左上角往右写出纸边，像地图上的地名），
    // 不截成"英…"；这时名字已经越过张数的位置，张数不写。
    let kn = k.max(s.name_min * p.dpr / t.size);
    let n = (((bottom - r[1] - pad) / (t.size * t.line_height * kn)).floor() as usize).clamp(1, t.max_lines.max(1.0) as usize);
    let mut rows = measure::wrap(p.name, t.size, (w - cw).max(0.0) / kn, n);
    let mut room = w - cw;
    if rows.last().is_some_and(|l| l.ends_with('…')) && !p.name.ends_with('…') {
        (rows, room, count) = (vec![p.name.to_string()], measure::width(p.name, t.size) * kn, None);
    }
    let top = r[1] + pad;
    let mut y = top + rows.len() as f32 * t.size * t.line_height * kn;
    text(out, rows, t, p.opacity, [x, top], room, kn);
    // 张数和名字第一行同一底线：两种字的字身底边对齐（行高里多出的一半在字身上下各一份）。
    if let Some(n) = count {
        let base = top + t.size * (t.line_height + 1.0) * kn / 2.0;
        let cy = base - c.size * (c.line_height + 1.0) * k / 2.0;
        let nw = measure::width(&n, c.size) * k;
        text(out, vec![n], c, p.opacity, [r[2] - pad - nw, cy], nw + c.size * k, k);
    }
    // 墨线：几何线，屏幕像素宽（远近一样粗）。
    let gap = s.rule_gap * k;
    if y + gap * 2.0 > bottom {
        return;
    }
    y += gap;
    line(out, &s.rule, [x, x + w], y, p);
    y += gap;
    // 子项：一行一个，放得下几行就几行；放不下时最后一行让给"还有 N 张"。
    let row = e.size * e.line_height * k;
    let fit = ((bottom - y) / row).floor().max(0.0) as usize;
    let shown = if total <= fit { total } else { fit.saturating_sub(1) };
    for &i in &p.entries[..shown] {
        put(out, (p.title)(i), e, [x, y], w, k, p.opacity, bars, theme);
        y += row;
        if !bars {
            line(out, &s.sep, [x, x + w], y, p);
        }
    }
    if shown < total && fit > 0 {
        let more = s.more_text.replace("{}", &(total - shown).to_string());
        let mw = measure::width(&more, m.size) * k;
        put(out, &more, m, [r[2] - pad - mw.min(w), y], w, k, p.opacity, bars, theme);
    }
}

/// 纸上一条横的几何线（墨线、细分隔线）：从 xs[0] 到 xs[1]，高 y，宽是屏幕像素。
fn line(out: &mut Vec<Prim>, st: &FrameStroke, xs: [f32; 2], y: f32, p: &Pivot) {
    out.push(Prim::Line { points: vec![[xs[0], y], [xs[1], y]], color: fade(st.color.0, p.opacity), width: st.width * p.dpr });
}

/// 一行字：截断到 w 宽加省略号；bars = 字太小，画一条和那行字一样长的淡墨条（[lod] greek），位置不变。
#[allow(clippy::too_many_arguments)]
fn put(out: &mut Vec<Prim>, s: &str, t: &TextStyle, origin: [f32; 2], w: f32, k: f32, opacity: f32, bars: bool, theme: &Theme) {
    let rows = measure::wrap(s, t.size, w / k, 1);
    if !bars {
        text(out, rows, t, opacity, origin, w, k);
        return;
    }
    let [ink, thick] = theme.lod.greek;
    let [r, g, b, a] = t.color.0;
    let (len, h) = (rows.first().map_or(0.0, |l| measure::width(l, t.size) * k).min(w), t.size * thick * k);
    let top = origin[1] + (t.size * t.line_height * k - h) / 2.0;
    out.push(Prim::Fill { rect: [origin[0], top, origin[0] + len, top + h], radius: 0.0, color: [r, g, b, a * t.opacity * ink * opacity] });
}

/// 一行名字（小号宋体）从 origin 起、不超过 w 宽，太长截断加省略号；窄得连一个字加省略号都放不下就不写（只剩"…"不是名字）。
fn caption(out: &mut Vec<Prim>, p: &Pivot, t: &TextStyle, origin: [f32; 2], w: f32) {
    if w >= measure::width("字…", t.size) * p.dpr {
        text(out, measure::wrap(p.name, t.size, w / p.dpr, 1), t, p.opacity, origin, w, p.dpr);
    }
}

/// 折好的几行字（屏幕像素）。折行、截断加省略号都由调用方用 measure::wrap 做好（和卡片同一条规则）。
/// scale：字样式的一个单位多少屏幕像素（dpr；纸叠的名字再乘它跟着纸缩的比例）。
fn text(out: &mut Vec<Prim>, rows: Vec<String>, t: &TextStyle, opacity: f32, origin: [f32; 2], max_w: f32, scale: f32) {
    out.push(Prim::Text(Text {
        text: rows.join("
"),
        font: t.font.0.to_string(),
        origin,
        size: t.size,
        weight: t.weight,
        line_height: t.line_height,
        max_width: max_w / scale,
        max_lines: rows.len() as u32,
        align: Align::Start,
        color: fade(t.color.0, t.opacity * opacity),
        scale,
        stroke: t.stroke,
    }));
}
