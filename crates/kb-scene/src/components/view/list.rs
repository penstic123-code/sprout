//! 列表画法（design/views.md）：按查询的排序一行一张卡。左边一个方框（勾 → done），标题，右边截止日期。
//! 放不下的最后一行写"还有 N 张"。点标题聚焦那张卡，点方框写 done。

use kb_domain::{prop::Value, view::{Row, Show}};
use kb_theme::TextStyle;

use crate::{
    components::Hit,
    draw::{Align, Rect},
    measure,
    painter::Painter,
    path::polyline,
};

use super::{parts, Drawing, Vx};

pub struct List;

/// 一行的版面：方框的格（整行高，好点）、标题从哪里起、行矩形。
struct Line<'a> {
    row: &'a Row,
    rect: Rect,
    tick: Rect,
    text_x: f32,
}

fn done(row: &Row) -> bool {
    row.props.iter().any(|(k, v)| k == "done" && *v == Value::Bool(true))
}

/// 版面：看得见的行，和放不下时"还有 N 张"那一行。
fn lay<'a>(vx: &Vx<'a>) -> (Vec<Line<'a>>, Option<(Rect, usize)>) {
    let (b, k, st) = (vx.body, vx.cx.k, vx.st);
    let pitch = parts::pitch(st, k);
    let rows = &vx.feed.rows;
    let (n, more) = parts::fit(b, pitch, rows.len());
    let gap = st.padding * k / 2.0;
    let side = parts::box_side(st, k);
    let lines = rows[..n]
        .iter()
        .enumerate()
        .map(|(i, row)| {
            let y = b[1] + i as f32 * pitch;
            Line { row, rect: [b[0], y, b[2], y + pitch], tick: [b[0], y, b[0] + side + gap, y + pitch], text_x: b[0] + side + gap }
        })
        .collect();
    let y = b[1] + n as f32 * pitch;
    (lines, more.then(|| ([b[0], y, b[2], y + pitch], rows.len() - n)))
}

impl Drawing for List {
    fn show(&self) -> Show {
        Show::List
    }

    fn build(&self, vx: &Vx, p: &mut Painter) {
        let (st, k) = (vx.st, p.k);
        let (lines, more) = lay(vx);
        let pitch = parts::pitch(st, k);
        let side = parts::box_side(st, k);
        for (i, l) in lines.iter().enumerate() {
            let [x0, y, x1, _] = l.rect;
            let sub = i as u32 * 4;
            if i > 0 {
                parts::sep(p, st, x0, x1, y, sub);
            }
            let finished = done(l.row);
            parts::check(p, st, [x0, y + (pitch - side) / 2.0], finished, sub + 1);
            // 右边的截止日期先量宽，标题让出这块。
            let due = l.row.props.iter().find(|(key, _)| key == "due").map(|(_, v)| parts::text_of(v));
            let due_w = due.as_deref().map_or(0.0, |d| measure::width(d, st.tag.size, st.tag.tracking) * k);
            if let Some(d) = &due {
                p.text(d, &st.tag, x1 - due_w, parts::text_top(&st.tag, k, y, pitch), due_w + st.padding * k, Align::Start, 1.0);
            }
            let room = (x1 - l.text_x - due_w - st.padding * k / 2.0).max(0.0);
            // 做完的：字换成 tag 色、压一道划线。
            let ts = if finished { TextStyle { color: st.tag.color, ..st.body } } else { st.body };
            p.text(&l.row.title, &ts, l.text_x, parts::text_top(&ts, k, y, pitch), room, Align::Start, 1.0);
            if finished {
                let w = (measure::width(&l.row.title, ts.size, ts.tracking) * k).min(room);
                let mid = y + pitch / 2.0;
                p.line(&polyline(&[[l.text_x, mid], [l.text_x + w, mid]], false), st.strike.color, st.strike.width * k, [0.0, 0.0], sub + 2);
            }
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
            .flat_map(|l| [(l.rect, Hit::Card(l.row.id)), (l.tick, Hit::Set(l.row.id, vec![(key.clone(), (!done(l.row)).to_string())]))])
            .collect()
    }
}
