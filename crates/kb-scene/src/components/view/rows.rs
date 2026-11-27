//! 列表、待办共用的一行：左边一个记号（方框或圆圈，点它写 done）、标题、做完的划线；"还有 N 张"那一行。
//! 两个画法只差记号的样子和右边放什么，版面、点击区、标题的画法在这里只有一份。

use kb_domain::{prop::Value, view::Row};
use kb_theme::{NodeStyle, TextStyle};

use crate::{
    components::Hit,
    draw::{Align, Rect},
    measure,
    painter::Painter,
    path::polyline,
};

use super::{parts, Vx};

/// 一行的版面：行矩形、记号的格（整行高，好点）、标题从哪里起。
pub struct Line<'a> {
    pub row: &'a Row,
    pub rect: Rect,
    pub mark: Rect,
    pub text_x: f32,
}

pub fn done(row: &Row) -> bool {
    row.prop("done") == Some(&Value::Bool(true))
}

/// 版面：看得见的行，和放不下时"还有 N 张"那一行。`side` 记号边长，`gap` 记号和标题的间距（屏幕像素）。
pub fn lay<'a>(vx: &Vx<'a>, side: f32, gap: f32) -> (Vec<Line<'a>>, Option<(Rect, usize)>) {
    let (b, pitch) = (vx.body, parts::pitch(vx.st, vx.cx.k));
    let rows = &vx.feed.rows;
    let (n, more) = parts::fit(b, pitch, rows.len());
    let lines = rows[..n]
        .iter()
        .enumerate()
        .map(|(i, row)| {
            let y = b[1] + i as f32 * pitch;
            Line { row, rect: [b[0], y, b[2], y + pitch], mark: [b[0], y, b[0] + side + gap, y + pitch], text_x: b[0] + side + gap }
        })
        .collect();
    let y = b[1] + n as f32 * pitch;
    (lines, more.then(|| ([b[0], y, b[2], y + pitch], rows.len() - n)))
}

/// 标题一行：做完的字换成 tag 色、压一道划线；`room` 是标题能占的宽，`sub` 起占两个子序号。
pub fn title(p: &mut Painter, st: &NodeStyle, l: &Line, room: f32, sub: u32) {
    let (k, y, pitch) = (p.k, l.rect[1], l.rect[3] - l.rect[1]);
    let finished = done(l.row);
    let ts = if finished { TextStyle { color: st.tag.color, ..st.body } } else { st.body };
    p.title(&l.row.title, &ts, l.text_x, parts::text_top(&ts, k, y, pitch), room, Align::Start, 1.0);
    if finished {
        let w = (measure::width(p.shown(&l.row.title), ts.size, ts.tracking) * k).min(room);
        let mid = y + pitch / 2.0;
        p.line(&polyline(&[[l.text_x, mid], [l.text_x + w, mid]], false), st.strike.color, st.strike.width * k, [0.0, 0.0], sub);
    }
}

/// "还有 N 张"。
pub fn more(p: &mut Painter, st: &NodeStyle, more: Option<(Rect, usize)>) {
    if let Some((r, n)) = more {
        p.text(&parts::more(n), &st.tag, r[0], parts::text_top(&st.tag, p.k, r[1], r[3] - r[1]), r[2] - r[0], Align::Start, 1.0);
    }
}

/// 点得到的：整行聚焦那张卡，记号写 done。
pub fn hits(vx: &Vx, lines: &[Line], hits: &mut Vec<(Rect, Hit)>) {
    let key = vx.feed.field("done");
    for l in lines {
        vx.card(hits, l.rect, l.row.id);
        hits.push((l.mark, Hit::Set(l.row.id, vec![(key.to_string(), (!done(l.row)).to_string())])));
    }
}
