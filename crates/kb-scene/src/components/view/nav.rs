//! 日历、时间线的翻页（design/views.md VW5「日期窗口」）：按住画面空处左右拖翻一个窗口，标题行右边的窗口名（"2026年11月"、"11月23日 – 29日"）点了回到今天。
//! 画法报两样点按处：整块画面 `Hit::Pager`（拖它翻页），翻开了别的窗口时窗口名 `Hit::Nav`（点它回来，这时才垫一块底像个钮）。
//! 翻的是界面状态不写库。窗口里的日子来自 feed 的钟；这几种画法共用这一份，画的同时报点。

use kb_domain::view::{Clock, Nav};

use crate::{components::Hit, draw::{contains, Align, Rect}, painter::Painter};

use super::{card, parts::{line_h, width}, Vx};

/// 拖了 d（屏幕像素）松手翻不翻：横着走够 threshold 且横比竖多才翻，一次只翻一个窗口；向左拖 = 下一个，向右拖 = 上一个。
pub fn turn(d: [f32; 2], threshold: f32) -> Option<Nav> {
    (d[0].abs() >= threshold && d[0].abs() > d[1].abs()).then_some(if d[0] < 0.0 { Nav::Next } else { Nav::Prev })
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

pub fn paint(vx: &Vx, c: &Clock, p: &mut Painter, hits: &mut Vec<(Rect, Hit)>) {
    let (st, k) = (vx.st, p.k);
    let (r, pad, gap) = (vx.cx.rect, st.padding * k, vx.cx.theme.week.gap * k * 2.0);
    // 先报整块画面：卡、把手在它后面报，压在上面。
    hits.push((vx.body, Hit::Pager(vx.cx.id)));
    let ts = &st.tag;
    let text = label(c);
    let (w, lh) = (width(&text, ts, k), line_h(ts, k));
    // 和标题同一行、竖着居中；宿主在右上角占了地方（主页的 ⋯ 钮）就让开。底块左右各出 gap，字不因有没有底块挪位置。
    let right = r[2] - pad.max(vx.cx.reserve + gap) - gap;
    let mid = r[1] + pad + super::title_h(st, k) / 2.0;
    // 窗口对着的不是今天 = 翻开了别的窗口。
    if c.anchor != c.now[..10] {
        let chip = [right - w - gap, mid - lh / 2.0 - gap / 2.0, right + gap, mid + lh / 2.0 + gap / 2.0];
        let round = (chip[3] - chip[1]) / 2.0;
        card::pill(p, chip, round, st.fill2);
        if vx.cx.pointer.is_some_and(|q| contains(chip, q)) {
            card::pill(p, chip, round, st.sep.color);
        }
        hits.push((chip, Hit::Nav(vx.cx.id, Nav::Today)));
    }
    p.text(&text, ts, right - w, mid - lh / 2.0, w + 1.0, Align::Start, 1.0);
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::components::pager_at;
    use kb_domain::Id;

    #[test]
    fn blank_drag_turns_while_click_and_entry_drag_stay() {
        let (view, card) = (Id(1), Id(2));
        // 写成函数：check-deps 不许 kb-scene 里出现四个小数的数组（防写死颜色）。
        let rect = |a: f32, b: f32, c: f32, d: f32| [a, b, c, d];
        // 报的顺序同月视图：收卡的格子、画面、一张卡和它的拉长把手。
        let hits = [
            (rect(0.0, 0.0, 100.0, 100.0), Hit::Drop(vec![])),
            (rect(0.0, 0.0, 100.0, 100.0), Hit::Pager(view)),
            (rect(0.0, 0.0, 100.0, 50.0), Hit::Drop(vec![])),
            (rect(10.0, 10.0, 40.0, 30.0), Hit::Card(card)),
            (rect(10.0, 28.0, 40.0, 30.0), Hit::Grip(card)),
        ];
        assert_eq!(pager_at(&hits, [70.0, 20.0]), Some(view), "格子底不挡翻页");
        assert_eq!(pager_at(&hits, [20.0, 20.0]), None, "拖卡照旧是挪它");
        assert_eq!(pager_at(&hits, [20.0, 29.0]), None, "拉长照旧");
        assert_eq!(pager_at(&hits, [170.0, 20.0]), None, "画面外（标题行）照旧");
        assert_eq!(turn([-60.0, 5.0], 48.0), Some(Nav::Next));
        assert_eq!(turn([60.0, -5.0], 48.0), Some(Nav::Prev));
        assert_eq!(turn([30.0, 0.0], 48.0), None, "没过门槛不翻（单击的抖动也在这里）");
        assert_eq!(turn([60.0, 90.0], 48.0), None, "竖着拖不翻");
    }
}
