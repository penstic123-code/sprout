//! 进度条画法（ui-redesign.md「主页规矩」进度）：一行 = 色签 + 名字，数在右，下面一根细条。配 `progress` 来源（主页的"学习进度"）、
//! `decks`（闪卡待复习）、`reading`（最近在读）。行里的 done / total 都明确才画数和细条，没有就在右边写状态词（未知进度不猜，同进度组件）、
//! 名字居中。点一行去哪按来源：聚焦进度组件、复习那个卡包、打开那本书。行带 `count` 时块名后的数是它们的和（今天到期几张）。
//! 细条粗细是样式 `rule.width`，条底 fill2，条的颜色取行的色板；色签在 `[component.view_chip]`。

use kb_domain::{
    view::{Feed, Row, Show, Source},
    Id,
};

use crate::{
    components::Hit,
    draw::{Align, Rect},
    measure,
    painter::Painter,
};

use super::{card, parts, Drawing, Vx};

pub struct Bars;

fn num(row: &Row, key: &str) -> Option<f32> {
    row.prop(key).and_then(|v| parts::text_of(v).parse().ok())
}

/// 做完的比例；分母不明确就没有。
fn fraction(row: &Row) -> Option<f32> {
    match (num(row, "done"), num(row, "total")) {
        (Some(d), Some(t)) if t > 0.0 => Some((d / t).clamp(0.0, 1.0)),
        _ => None,
    }
}

/// 右边写的：明确的 "done / total"，否则状态词。
fn tail(row: &Row) -> Option<String> {
    match (num(row, "done"), num(row, "total")) {
        (Some(d), Some(t)) => Some(format!("{d} / {t}")),
        _ => row.prop("state").map(parts::text_of),
    }
}

impl Drawing for Bars {
    fn show(&self) -> Show {
        Show::Bars
    }

    fn count(&self, feed: &Feed) -> usize {
        let counted: Vec<f32> = feed.rows.iter().filter_map(|r| num(r, "count")).collect();
        if counted.is_empty() { feed.rows.len() } else { counted.iter().sum::<f32>() as usize }
    }

    fn paint(&self, vx: &Vx, p: &mut Painter, hits: &mut Vec<(Rect, Hit)>) {
        let (st, k, theme) = (vx.st, p.k, vx.cx.theme);
        let chip = theme.component_style(kb_domain::view::KIND, "chip");
        let (b, pitch) = (vx.body, parts::pitch(st, k));
        let (n, more) = parts::fit(b, pitch, vx.feed.rows.len());
        let (gap, bar_h) = (st.padding * k / 2.0, st.rule.width * k);
        let (cw, ch) = (chip.size[0] * k, chip.size[1] * k);
        let line_h = st.body.size * st.body.line_height * k;
        for (i, row) in vx.feed.rows[..n].iter().enumerate() {
            let y = b[1] + i as f32 * pitch;
            let hit = match vx.view.source {
                Source::Decks => Hit::Study((row.id != Id(0)).then_some(row.id)),
                Source::Reading => Hit::Book(row.id),
                _ => Hit::Focus(row.id),
            };
            hits.push(([b[0], y, b[2], y + pitch], hit));
            let done = fraction(row);
            let top = y + (pitch - line_h - done.map_or(0.0, |_| gap + bar_h)) / 2.0;
            let color = row.chip.as_ref().and_then(|c| card::chip_solid(theme, c));
            let mut x = b[0];
            if let Some(c) = color {
                card::pill(p, [x, top + (line_h - ch) / 2.0, x + cw, top + (line_h + ch) / 2.0], chip.radius * k, c);
                x += cw + gap * 2.0;
            }
            let right = tail(row);
            let tw = right.as_deref().map_or(0.0, |t| measure::width(t, st.tag.size, st.tag.tracking) * k);
            if let Some(t) = &right {
                p.text(t, &st.tag, b[2] - tw, top + (line_h - st.tag.size * st.tag.line_height * k) / 2.0, tw + gap, Align::Start, 1.0);
            }
            p.title(&row.title, &st.body, x, top, (b[2] - x - tw - gap * 2.0).max(0.0), Align::Start, 1.0);
            if let Some(f) = done {
                let by = top + line_h + gap;
                card::pill(p, [b[0], by, b[2], by + bar_h], bar_h / 2.0, st.fill2);
                if let (Some(c), true) = (color, f > 0.0) {
                    card::pill(p, [b[0], by, b[0] + (b[2] - b[0]) * f, by + bar_h], bar_h / 2.0, c);
                }
            }
        }
        if more {
            let y = b[1] + n as f32 * pitch;
            // 这里一行是一个组件、卡包或书，不是一张卡，不能用“还有 N 张”。
            p.text(&format!("还有 {} 项", vx.feed.rows.len() - n), &st.tag, b[0], parts::text_top(&st.tag, k, y, pitch), b[2] - b[0], Align::Start, 1.0);
        }
    }
}
