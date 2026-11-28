//! 看板画法（design/views.md）：按查询的 `group` 那个属性分列，列的先后 = 值在结果里第一次出现的先后；
//! 列表值的卡在每一项的列里都出现，没写这个属性的卡在最后一列"—"。每列顶上一行列名 + 张数，下面一张张小卡（card.rs）。
//! 列宽 = 纸宽平分，不超过一张卡的最宽；窄到半张卡宽以下就少放几列。一列放不下的最后一行写"还有 N 张"。
//! 拖一张卡到别的列 = 写上那一列的值（`Hit::Drop`，连同查询里能写回的条件）；"—"那列不收（不删属性）。
//! 没写 `group` 的看板只有一列，就是全部的卡。

use kb_domain::{prop::Value, view::{Row, Show}};
use kb_theme::NodeStyle;

use crate::{
    components::Hit,
    draw::{Align, Prim, Rect},
    measure,
    painter::Painter,
};

use super::{card, parts, Drawing, Vx};

pub struct Board;

struct Column<'a> {
    /// 这一列的值（frontmatter 写法）；None = 没写这个属性的那一列，或没有分组时的唯一一列。
    value: Option<String>,
    label: String,
    rect: Rect,
    cards: Vec<(&'a Row, Rect)>,
    total: usize,
}

/// 卡在这个属性上落在哪几列：列表值每一项一列，别的就是自己那一个值。
fn values(row: &Row, key: &str) -> Vec<String> {
    match row.prop(key) {
        Some(Value::List(items)) => items.clone(),
        Some(Value::Bool(b)) => vec![b.to_string()],
        Some(Value::Text(s) | Value::Number(s) | Value::Date(s)) => vec![s.clone()],
        None => Vec::new(),
    }
}

/// 没写分组属性的那一列的名字。
const NONE: &str = "—";

fn lay<'a>(vx: &Vx<'a>, cs: &NodeStyle) -> Vec<Column<'a>> {
    let (b, k, st) = (vx.body, vx.cx.k, vx.st);
    let rows = &vx.feed.rows;
    // 先按值分好组（值第一次出现的先后），最后是没写的。
    let mut groups: Vec<(Option<String>, Vec<&Row>)> = Vec::new();
    let mut push = |v: Option<String>, r: &'a Row| match groups.iter_mut().find(|(g, _)| *g == v) {
        Some((_, list)) => list.push(r),
        None => groups.push((v, vec![r])),
    };
    for r in rows {
        match &vx.feed.group {
            Some(key) => {
                let vs = values(r, key);
                if vs.is_empty() {
                    push(None, r);
                }
                for v in vs {
                    push(Some(v), r);
                }
            }
            None => push(None, r),
        }
    }
    if let Some(i) = groups.iter().position(|(g, _)| g.is_none()) {
        let none = groups.remove(i);
        groups.push(none);
    }
    let gap = st.padding * k;
    let max_w = cs.size[0] * k;
    let full = b[2] - b[0];
    let fits = ((full + gap) / (max_w / 2.0 + gap)).floor().max(1.0) as usize;
    groups.truncate(fits);
    let n = groups.len().max(1) as f32;
    let w = ((full - gap * (n - 1.0)) / n).min(max_w);
    let pitch = parts::pitch(st, k);
    groups
        .into_iter()
        .enumerate()
        .map(|(i, (value, list))| {
            let x = b[0] + i as f32 * (w + gap);
            let mut y = b[1] + pitch;
            let mut cards = Vec::new();
            for (j, r) in list.iter().enumerate() {
                let h = card::size(vx.cx.theme, r, cs, k, w, true, false)[1];
                // 后面还有卡时要给"还有 N 张"留一行。
                let floor = if j + 1 < list.len() { b[3] - pitch } else { b[3] };
                if y + h > floor {
                    break;
                }
                cards.push((*r, [x, y, x + w, y + h]));
                y += h + gap / 2.0;
            }
            let label = value.clone().unwrap_or_else(|| if vx.feed.group.is_some() { NONE.to_string() } else { String::new() });
            Column { value, label, rect: [x, b[1], x + w, b[3]], cards, total: list.len() }
        })
        .collect()
}

impl Drawing for Board {
    fn show(&self) -> Show {
        Show::Board
    }

    fn paint(&self, vx: &Vx, p: &mut Painter, hits: &mut Vec<(Rect, Hit)>) {
        let (st, k) = (vx.st, p.k);
        let mut looks = card::Looks::new(vx.cx.theme);
        let (dim, base) = (parts::dim(vx.cx.theme), p.opacity);
        let mut lifted = None;
        // 未分组的看板（如日程页的长期/中期目标）：不画列底框和重复张数，从左上角起多列自动排布。
        if vx.feed.group.is_none() {
            let b = vx.body;
            let gap = st.padding * k;
            let cs = looks.get(None, false);
            let max_w = cs.size[0] * k;
            let full = (b[2] - b[0]).max(0.0);
            let per_row = ((full + gap) / (max_w / 2.0 + gap)).floor().max(1.0) as usize;
            let w = ((full - gap * (per_row as f32 - 1.0)) / per_row as f32).min(max_w).max(0.0);
            let pitch = parts::pitch(st, k);
            let rows = &vx.feed.rows;
            let mut placed = Vec::new();
            let (mut col, mut y, mut row_h) = (0usize, b[1], 0.0f32);
            for (j, r) in rows.iter().enumerate() {
                let h = card::size(vx.cx.theme, r, cs, k, w, true, false)[1];
                let floor = if j + 1 < rows.len() { b[3] - pitch } else { b[3] };
                if y + h > floor {
                    break;
                }
                let x = b[0] + col as f32 * (w + gap);
                placed.push((r, [x, y, x + w, y + h]));
                row_h = row_h.max(h);
                col += 1;
                if col >= per_row {
                    col = 0;
                    y += row_h + gap / 2.0;
                    row_h = 0.0;
                }
            }
            for &(row, rect) in &placed {
                vx.card(hits, rect, row.id);
                if vx.cx.lift.is_some_and(|(id, _)| id == row.id) {
                    lifted.get_or_insert((row, rect));
                    continue;
                }
                p.opacity = if vx.feed.lit(row) { base } else { base * dim };
                card::paint(p, row, rect, card::style(&mut looks, row, false), true, None);
            }
            p.opacity = base;
            if rows.len() > placed.len() {
                let more_y = if col > 0 { y + row_h + gap / 2.0 } else { y };
                p.text(&parts::more(rows.len() - placed.len()), &st.tag, b[0], parts::text_top(&st.tag, k, more_y, pitch), full, Align::Start, 1.0);
            }
            if let (Some((row, rc)), Some((_, [dx, dy]))) = (lifted, vx.cx.lift) {
                card::paint(p, row, [rc[0] + dx, rc[1] + dy, rc[2] + dx, rc[3] + dy], card::style(&mut looks, row, true), true, None);
            }
            return;
        }
        let cols = lay(vx, looks.get(None, false));
        // 拖一张卡到别的列 = 写上那一列的值；"—"那列不收。卡压在列上面。
        for c in &cols {
            if let (Some(key), Some(v)) = (&vx.feed.group, &c.value) {
                let mut props = vx.feed.drop.clone();
                props.push((vx.feed.field(key).to_string(), v.clone()));
                hits.push((c.rect, Hit::Drop(props)));
            }
        }
        let pitch = parts::pitch(st, k);
        for c in &cols {
            let r = c.rect;
            // 列的底（主题 fill2，透明就不画）。
            if st.fill2.0[3] > 0.0 {
                p.out.push(Prim::Fill { rect: r, radius: st.radius * k / 2.0, corner: 1.0, color: p.fade(st.fill2) });
            }
            let pad = st.padding * k / 2.0;
            let count = c.total.to_string();
            let lw = measure::width(&c.label, st.tag.size, st.tag.tracking) * k;
            let top = parts::text_top(&st.tag, k, r[1], pitch);
            p.text(&c.label, &st.tag, r[0] + pad, top, r[2] - r[0] - pad * 2.0, Align::Start, 1.0);
            p.text(&count, &st.tag, r[0] + pad * 2.0 + lw, top, r[2] - r[0], Align::Start, 1.0);
            for &(row, rect) in &c.cards {
                vx.card(hits, rect, row.id);
                if vx.cx.lift.is_some_and(|(id, _)| id == row.id) {
                    lifted.get_or_insert((row, rect));
                    continue;
                }
                p.opacity = if vx.feed.lit(row) { base } else { base * dim };
                card::paint(p, row, rect, card::style(&mut looks, row, false), true, None);
            }
            p.opacity = base;
            if c.total > c.cards.len() {
                let y = c.cards.last().map_or(r[1] + pitch, |(_, rc)| rc[3]);
                p.text(&parts::more(c.total - c.cards.len()), &st.tag, r[0] + pad, parts::text_top(&st.tag, k, y, pitch), r[2] - r[0], Align::Start, 1.0);
            }
        }
        if let (Some((row, rc)), Some((_, [dx, dy]))) = (lifted, vx.cx.lift) {
            card::paint(p, row, [rc[0] + dx, rc[1] + dy, rc[2] + dx, rc[3] + dy], card::style(&mut looks, row, true), true, None);
        }
    }
}
