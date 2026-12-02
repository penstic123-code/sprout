//! 待办画法（ui-redesign.md「主页规矩」待办；主页的"今天"）：一行 = 圈 + 标题 + 时间 + 区域色签。
//! 点圈写 done，做完的圈涂实加勾、字变浅加划线；点标题聚焦那张卡。张数 = 没做完的（块名旁边的数）。
//! 时间只写日期里 `T` 后面的 HH:MM（这个视图是"某一天的待办"，没带时刻的不写）。圈在 `[component.view_ring]`，色签在 `[component.view_chip]`。

use kb_domain::view::{Feed, Row, Show};

use crate::{
    components::Hit,
    draw::{Align, Rect},
    measure,
    painter::Painter,
};

use super::{card, parts, rows, Drawing, Vx};

pub struct Todo;

/// due 里的 HH:MM（没带时刻就没有）。
fn time(row: &Row) -> Option<String> {
    row.prop("due").and_then(|v| parts::text_of(v).split_once(' ').map(|(_, t)| t.to_string()))
}

impl Drawing for Todo {
    fn show(&self) -> Show {
        Show::Todo
    }

    fn count(&self, feed: &Feed) -> usize {
        feed.rows.iter().filter(|r| !rows::done(r)).count()
    }

    fn paint(&self, vx: &Vx, p: &mut Painter, hits: &mut Vec<(Rect, Hit)>) {
        let (st, k, theme) = (vx.st, p.k, vx.cx.theme);
        let (ring, chip) = (theme.component_style(kb_domain::view::KIND, "ring"), theme.component_style(kb_domain::view::KIND, "chip"));
        let pitch = parts::pitch(st, k);
        let (side, gap) = (ring.size[0] * k, st.padding * k);
        // plain：不留圈的位置，标题顶左。
        let (mut lines, mut more) = if vx.view.plain { rows::lay(vx, 0.0, 0.0) } else { rows::lay(vx, side, gap) };
        // 拖着的行跟手浮起，它下面的行往上收拢一格，不留空行。
        if let Some(g) = vx.cx.lift.and_then(|(id, _)| lines.iter().position(|l| l.row.id == id)) {
            for l in &mut lines[g + 1..] {
                l.rect = [l.rect[0], l.rect[1] - pitch, l.rect[2], l.rect[3] - pitch];
                l.mark = [l.mark[0], l.mark[1] - pitch, l.mark[2], l.mark[3] - pitch];
            }
            if let Some((r, _)) = more.as_mut() {
                *r = [r[0], r[1] - pitch, r[2], r[3] - pitch];
            }
        }
        let (cw, ch) = (chip.size[0] * k, chip.size[1] * k);
        let lifted = vx.cx.lift.and_then(|(id, d)| lines.iter().find(|l| l.row.id == id).map(|l| (l, d)));
        for (i, l) in lines.iter().enumerate().filter(|(_, l)| lifted.is_none_or(|(x, _)| x.row.id != l.row.id)) {
            let [x0, y, x1, _] = l.rect;
            let sub = i as u32 * 4;
            if y > vx.body[1] {
                parts::sep(p, st, x0, x1, y, sub);
            }
            let finished = rows::done(l.row);
            if !vx.view.plain {
                parts::ring(p, &ring, st.fill, [x0, y + (pitch - side) / 2.0], side, finished, sub + 1);
            }
            // 右边：色签贴边，时间在它左边；标题让出这两块。
            let mut right = x1;
            if let Some(c) = l.row.chip.as_ref().and_then(|c| card::chip_solid(theme, c)) {
                card::pill(p, [x1 - cw, y + (pitch - ch) / 2.0, x1, y + (pitch + ch) / 2.0], chip.radius * k, c);
                right = x1 - cw - gap;
            }
            if let Some(t) = time(l.row) {
                let w = measure::width(&t, st.tag.size, st.tag.tracking) * k;
                p.text(&t, &st.tag, right - w, parts::text_top(&st.tag, k, y, pitch), w + gap, Align::Start, 1.0);
                right -= w + gap;
            }
            rows::title(p, st, l, (right - l.text_x).max(0.0), sub + 2);
        }
        // 拖着的行（待安排拖进周历）：浮起的一张小卡跟手（它下面的行已收拢）。
        if let Some((l, [dx, dy])) = lifted {
            let mut looks = card::Looks::new(theme);
            let st = card::style(&mut looks, l.row, true);
            let [w, h] = card::size(theme, l.row, st, k, (l.rect[2] - l.rect[0]).min(st.size[0] * k), true, false);
            let (x, y) = (l.rect[0] + dx, l.rect[1] + (pitch - h) / 2.0 + dy);
            card::paint(p, l.row, [x, y, x + w, y + h], st, true, None);
        }
        rows::more(p, st, more);
        rows::hits(vx, &lines, hits);
    }
}
