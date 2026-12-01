//! 表格画法（design/views.md）：一行一张卡，第一列标题，其余列是属性（视图的 `columns`，不写就是行里出现过的全部）。
//! 列宽看内容：每列取列头和看得见的格子里最宽的字；标题列最多占一半，其余列从左往右放得下几列放几列，剩下的宽给标题列。
//! 是非格画方框，点它写反过来的值；点别处聚焦那张卡。表格组件（components/sheet.rs）用同一份画法：行、列都只取自 `Feed`，
//! 所以 `paint` / `cells` 只收 `Feed`、一块地方、样式，数据来自卡还是组件自己的格子它不管。

use kb_domain::{prop::Value, view::{Feed, Row, Show}};
use kb_theme::NodeStyle;

use crate::{
    components::Hit,
    draw::{Align, Rect},
    measure,
    painter::Painter,
};

use super::{parts, Drawing, Vx};

pub struct Table;

/// 一列：属性名（None = 标题列）、左边、宽。
struct Col<'a> {
    key: Option<&'a str>,
    x: f32,
    w: f32,
}

/// 表格的版面：画和报点用同一份（`paint` 交回它）。
pub struct Lay<'a> {
    cols: Vec<Col<'a>>,
    /// 列头那一行的顶边、行的顶边、一行多高。
    head: f32,
    rows: Vec<(&'a Row, f32)>,
    pitch: f32,
    more: Option<(f32, usize)>,
}

impl Lay<'_> {
    /// 每个看得见的格子：矩形、第几行（`feed.rows` 里）、第几列（0 = 标题列，其余是 `feed.columns` 的下标加一）。表格组件按它报点击。
    pub fn cells(&self) -> impl Iterator<Item = (Rect, usize, usize)> + '_ {
        self.rows.iter().enumerate().flat_map(move |(i, (_, y))| self.cols.iter().enumerate().map(move |(j, c)| ([c.x, *y, c.x + c.w, y + self.pitch], i, j)))
    }
}

fn lay<'a>(p: &Painter, feed: &'a Feed, b: Rect, st: &NodeStyle, k: f32) -> Lay<'a> {
    let pitch = parts::pitch(st, k);
    let all = &feed.rows;
    let below = [b[0], b[1] + pitch, b[2], b[3]];
    let (n, more) = parts::fit(below, pitch, all.len());
    let rows: Vec<(&Row, f32)> = all[..n].iter().enumerate().map(|(i, r)| (r, below[1] + i as f32 * pitch)).collect();
    let wide = |s: &str, ts: &kb_theme::TextStyle| measure::width(s, ts.size, ts.tracking) * k;
    let gap = st.padding * k;
    let full = b[2] - b[0];
    let title = rows.iter().map(|(r, _)| wide(p.shown(&r.title), &st.body)).fold(0.0, f32::max).min(full / 2.0);
    let mut cols = vec![Col { key: None, x: b[0], w: title }];
    let mut used = title;
    for (j, key) in feed.columns.iter().enumerate() {
        let head = feed.heads.get(j + 1).unwrap_or(key);
        let w = rows
            .iter()
            .map(|(r, _)| match r.prop(key) {
                Some(Value::Bool(_)) => parts::box_side(st, k),
                Some(v) => wide(&parts::text_of(v), &st.body),
                None => 0.0,
            })
            .fold(wide(head, &st.tag), f32::max);
        if used + gap + w > full {
            break;
        }
        cols.push(Col { key: Some(key), x: 0.0, w });
        used += gap + w;
    }
    // 剩下的宽给标题列，再从左往右排出每列的左边。
    cols[0].w += full - used;
    let mut x = b[0];
    for c in &mut cols {
        c.x = x;
        x += c.w + gap;
    }
    let shown = rows.len();
    Lay { cols, head: b[1], rows, pitch, more: more.then(|| (below[1] + shown as f32 * pitch, all.len() - shown)) }
}

/// 画表格：列头、每行的格子。`feed.heads` 非空时列头取它（含标题列），否则列头就是属性名、标题列没有列头。交回版面（报点用）。
pub fn paint<'a>(feed: &'a Feed, b: Rect, st: &NodeStyle, p: &mut Painter) -> Lay<'a> {
    let k = p.k;
    let pitch = parts::pitch(st, k);
    let l = lay(p, feed, b, st, k);
    // 列宽正好是字的估宽：给折行的宽度再借半个列间距。否则宽度 ×k 再 ÷k 的浮点误差会让"刚好放下"逐帧变成"放不下"，缩放时列头、格子字在全文和省略号之间闪。
    let room = |c: &Col| c.w + st.padding * k / 2.0;
    for (j, c) in l.cols.iter().enumerate() {
        if let Some(key) = feed.heads.get(j).map(String::as_str).or(c.key) {
            p.text(key, &st.tag, c.x, parts::text_top(&st.tag, k, l.head, pitch), room(c), Align::Start, 1.0);
        }
    }
    for (i, (row, y)) in l.rows.iter().enumerate() {
        let sub = i as u32 * 8;
        parts::sep(p, st, b[0], b[2], *y, sub);
        for (j, c) in l.cols.iter().enumerate() {
            match c.key.map(|key| row.prop(key)) {
                None => _ = p.title(&row.title, &st.body, c.x, parts::text_top(&st.body, k, *y, pitch), room(c), Align::Start, 1.0),
                Some(Some(Value::Bool(on))) => parts::check(p, st, [c.x, y + (pitch - parts::box_side(st, k)) / 2.0], *on, sub + j as u32 + 1),
                Some(Some(v)) => _ = p.text(&parts::text_of(v), &st.body, c.x, parts::text_top(&st.body, k, *y, pitch), room(c), Align::Start, 1.0),
                Some(None) => {}
            }
        }
    }
    if let Some((y, n)) = l.more {
        p.text(&parts::more(n), &st.tag, b[0], parts::text_top(&st.tag, k, y, pitch), b[2] - b[0], Align::Start, 1.0);
    }
    l
}

impl Drawing for Table {
    fn show(&self) -> Show {
        Show::Table
    }

    fn paint(&self, vx: &Vx, p: &mut Painter, hits: &mut Vec<(Rect, Hit)>) {
        let b = vx.body;
        let l = paint(vx.feed, b, vx.st, p);
        let pitch = l.pitch;
        for (row, y) in &l.rows {
            vx.card(hits, [b[0], *y, b[2], y + pitch], row.id);
            for c in &l.cols {
                if let Some(key) = c.key
                    && let Some(Value::Bool(on)) = row.prop(key)
                {
                    hits.push(([c.x, *y, c.x + c.w, y + pitch], Hit::Set(row.id, vec![(vx.feed.field(key).to_string(), (!on).to_string())])));
                }
            }
        }
    }
}
