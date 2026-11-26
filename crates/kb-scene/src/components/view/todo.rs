//! 待办画法（ui-redesign.md「主页规矩」待办；主页的"今天"）：一行 = 圈 + 标题 + 时间 + 区域色签。
//! 点圈写 done，做完的圈涂实加勾、字变浅加划线；点标题聚焦那张卡。张数 = 没做完的（块名旁边的数）。
//! 时间只写日期里 `T` 后面的 HH:MM（这个视图是"某一天的待办"，没带时刻的不写）。圈在 `[component.view_ring]`，色签在 `[component.view_chip]`。

use kb_domain::{prop::Value, view::{Feed, Row, Show}};
use kb_theme::TextStyle;

use crate::{
    components::Hit,
    draw::{Align, Rect},
    measure,
    painter::Painter,
    path::polyline,
};

use super::{card, parts, Drawing, Vx};

pub struct Todo;

struct Line<'a> {
    row: &'a Row,
    rect: Rect,
    ring: Rect,
    text_x: f32,
}

fn done(row: &Row) -> bool {
    row.props.iter().any(|(k, v)| k == "done" && *v == Value::Bool(true))
}

/// due 里的 HH:MM（没带时刻就没有）。
fn time(row: &Row) -> Option<String> {
    row.props.iter().find(|(k, _)| k == "due").and_then(|(_, v)| parts::text_of(v).split_once(' ').map(|(_, t)| t.to_string()))
}

fn lay<'a>(vx: &Vx<'a>) -> (Vec<Line<'a>>, Option<(Rect, usize)>) {
    let (b, k) = (vx.body, vx.cx.k);
    let pitch = parts::pitch(vx.st, k);
    let side = vx.cx.theme.component_style(kb_domain::view::KIND, "ring").size[0] * k;
    let gap = vx.st.padding * k;
    let rows = &vx.feed.rows;
    let (n, more) = parts::fit(b, pitch, rows.len());
    let lines = rows[..n]
        .iter()
        .enumerate()
        .map(|(i, row)| {
            let y = b[1] + i as f32 * pitch;
            Line { row, rect: [b[0], y, b[2], y + pitch], ring: [b[0], y, b[0] + side + gap, y + pitch], text_x: b[0] + side + gap }
        })
        .collect();
    let y = b[1] + n as f32 * pitch;
    (lines, more.then(|| ([b[0], y, b[2], y + pitch], rows.len() - n)))
}

impl Drawing for Todo {
    fn show(&self) -> Show {
        Show::Todo
    }

    fn count(&self, feed: &Feed) -> usize {
        feed.rows.iter().filter(|r| !done(r)).count()
    }

    fn build(&self, vx: &Vx, p: &mut Painter) {
        let (st, k, theme) = (vx.st, p.k, vx.cx.theme);
        let (ring, chip) = (theme.component_style(kb_domain::view::KIND, "ring"), theme.component_style(kb_domain::view::KIND, "chip"));
        let mut looks = card::Looks::new(theme);
        let (lines, more) = lay(vx);
        let pitch = parts::pitch(st, k);
        let (side, gap) = (ring.size[0] * k, st.padding * k);
        let (cw, ch) = (chip.size[0] * k, chip.size[1] * k);
        let lifted = vx.cx.lift.and_then(|(id, d)| lines.iter().find(|l| l.row.id == id).map(|l| (l, d)));
        for (i, l) in lines.iter().enumerate().filter(|(_, l)| lifted.is_none_or(|(x, _)| x.row.id != l.row.id)) {
            let [x0, y, x1, _] = l.rect;
            let sub = i as u32 * 4;
            if i > 0 {
                parts::sep(p, st, x0, x1, y, sub);
            }
            let finished = done(l.row);
            parts::ring(p, &ring, st.fill, [x0, y + (pitch - side) / 2.0], side, finished, sub + 1);
            // 右边：色签贴边，时间在它左边；标题让出这两块。
            let mut right = x1;
            if let Some(c) = card::solid(&mut looks, l.row.chip.as_ref().and_then(|c| c.tint.as_deref())) {
                card::pill(p, [x1 - cw, y + (pitch - ch) / 2.0, x1, y + (pitch + ch) / 2.0], chip.radius * k, kb_theme::Rgba(c.0));
                right = x1 - cw - gap;
            }
            if let Some(t) = time(l.row) {
                let w = measure::width(&t, st.tag.size, st.tag.tracking) * k;
                p.text(&t, &st.tag, right - w, parts::text_top(&st.tag, k, y, pitch), w + gap, Align::Start, 1.0);
                right -= w + gap;
            }
            let room = (right - l.text_x).max(0.0);
            let ts = if finished { TextStyle { color: st.tag.color, ..st.body } } else { st.body };
            p.text(&l.row.title, &ts, l.text_x, parts::text_top(&ts, k, y, pitch), room, Align::Start, 1.0);
            if finished {
                let w = (measure::width(&l.row.title, ts.size, ts.tracking) * k).min(room);
                let mid = y + pitch / 2.0;
                p.line(&polyline(&[[l.text_x, mid], [l.text_x + w, mid]], false), st.strike.color, st.strike.width * k, [0.0, 0.0], sub + 2);
            }
        }
        // 拖着的行（待安排拖进周历）：浮起的一张小卡跟手，原处留空。
        if let Some((l, [dx, dy])) = lifted {
            let st = card::style(&mut looks, l.row, true);
            let [w, h] = card::size(l.row, st, k, (l.rect[2] - l.rect[0]).min(st.size[0] * k), true);
            let (x, y) = (l.rect[0] + dx, l.rect[1] + (pitch - h) / 2.0 + dy);
            card::paint(p, l.row, [x, y, x + w, y + h], st, true);
        }
        if let Some((r, n)) = more {
            p.text(&parts::more(n), &st.tag, r[0], parts::text_top(&st.tag, k, r[1], pitch), r[2] - r[0], Align::Start, 1.0);
        }
    }

    fn hits(&self, vx: &Vx) -> Vec<(Rect, Hit)> {
        let key = vx.feed.field("done").to_string();
        let (lines, _) = lay(vx);
        lines
            .iter()
            .flat_map(|l| [(l.rect, Hit::Card(l.row.id)), (l.ring, Hit::Set(l.row.id, vec![(key.clone(), (!done(l.row)).to_string())]))])
            .collect()
    }
}
