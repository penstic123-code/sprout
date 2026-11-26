//! 日历、时间线的翻页（design/views.md VW5「日期窗口」）：标题行右边一行窗口名（"2026年11月"、"11月23日 – 29日"）加三颗钮：
//! 上一页、回到今天、下一页。三颗都是图标钮（尖括号、圆点），窗口名只是状态。点它发 `Hit::Nav`，翻的是界面状态不写库。
//! 窗口里的日子来自 feed 的钟；这几种画法共用这一份，画和报点用同一个 `layout`。

use kb_domain::view::{Clock, Nav};

use crate::{components::Hit, draw::{Align, Rect}, painter::Painter, path::polyline};

use super::{card, parts::{line_h, width}, Vx};

/// 三颗钮的矩形（左到右：上一页、今天、下一页）和窗口名右边缘（它在钮的左边）。
struct Bar {
    keys: [(Nav, Rect); 3],
    label_right: f32,
}

fn layout(vx: &Vx) -> Bar {
    let (r, k, w) = (vx.cx.rect, vx.cx.k, &vx.cx.theme.week);
    let pad = vx.st.padding * k;
    let (side, gap) = (w.nav * k, w.gap * k * 2.0);
    // 和标题同一行：顶边 padding，竖着居中。
    let top = r[1] + pad + (super::title_h(vx.st, k) - side) / 2.0;
    // 第 i 颗（从左数），右边缘贴着标题行右边的 padding。
    let at = |i: usize| {
        let from_right = (2 - i) as f32;
        let x = r[2] - pad - (from_right + 1.0) * side - from_right * gap;
        [x, top, x + side, top + side]
    };
    Bar { keys: [(Nav::Prev, at(0)), (Nav::Today, at(1)), (Nav::Next, at(2))], label_right: at(0)[0] - gap }
}

fn num(date: &str, at: std::ops::Range<usize>) -> &str {
    date[at].trim_start_matches('0')
}

/// 窗口名：一天写"11月26日 周四"，一周写"11月23日 – 29日"（跨月写全），更长的是月，写"2026年11月"。
fn label(c: &Clock) -> String {
    let (first, last) = (&c.days[0], &c.days[c.days.len() - 1]);
    let md = |d: &str| format!("{}月{}日", num(d, 5..7), num(d, 8..10));
    match c.days.len() {
        1 => format!("{} {}", md(&first.date), first.name),
        7 => {
            let end = if first.date[..7] == last.date[..7] { format!("{}日", num(&last.date, 8..10)) } else { md(&last.date) };
            format!("{} – {end}", md(&first.date))
        }
        _ => format!("{}年{}月", &c.anchor[..4], num(&c.anchor, 5..7)),
    }
}

pub fn build(vx: &Vx, c: &Clock, p: &mut Painter) {
    let (st, k) = (vx.st, p.k);
    let bar = layout(vx);
    let ts = &st.tag;
    let text = label(c);
    let w = width(&text, ts, k);
    let mid = (bar.keys[1].1[1] + bar.keys[1].1[3]) / 2.0;
    p.text(&text, ts, bar.label_right - w, mid - line_h(ts, k) / 2.0, w + 1.0, Align::Start, 1.0);
    for (nav, r) in &bar.keys {
        card::pill(p, *r, (r[2] - r[0]) / 2.0, st.fill2);
        let (cx, cy, s) = ((r[0] + r[2]) / 2.0, mid, vx.cx.theme.week.gap * k);
        let ink = st.rule.color;
        match nav {
            Nav::Today => card::pill(p, [cx - s, cy - s, cx + s, cy + s], s, ink),
            // 尖括号：向左是上一页，向右是下一页。
            _ => {
                let d = if *nav == Nav::Prev { -1.0 } else { 1.0 };
                p.line(&polyline(&[[cx - d * s, cy - s * 2.0], [cx + d * s, cy], [cx - d * s, cy + s * 2.0]], false), ink, st.rule.width * k, [0.0, 0.0], 0);
            }
        }
    }
}

pub fn hits(vx: &Vx) -> Vec<(Rect, Hit)> {
    layout(vx).keys.into_iter().map(|(n, r)| (r, Hit::Nav(n))).collect()
}
