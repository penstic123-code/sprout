//! 进度条画法（ui-redesign.md「主页规矩」进度；主页的"学习进度"，配 `progress` 来源）：一行 = 区域色签 + 名字，数在右，下面一根细条。
//! 行里的 done / total 都明确才画数和细条，没有就在右边写状态词（未知进度不猜，同进度组件）。点一行报 `Hit::Focus`（聚焦那个进度组件）。
//! 细条粗细是样式 `rule.width`，条底 fill2，条的颜色取行的色板；色签在 `[component.view_chip]`。

use kb_domain::view::{Row, Show};

use crate::{
    components::Hit,
    draw::{Align, Rect},
    measure,
    painter::Painter,
};

use super::{card, parts, Drawing, Vx};

pub struct Bars;

fn num(row: &Row, key: &str) -> Option<f32> {
    row.props.iter().find(|(k, _)| k == key).and_then(|(_, v)| parts::text_of(v).parse().ok())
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
        _ => row.props.iter().find(|(k, _)| k == "state").map(|(_, v)| parts::text_of(v)),
    }
}

impl Drawing for Bars {
    fn show(&self) -> Show {
        Show::Bars
    }

    fn build(&self, vx: &Vx, p: &mut Painter) {
        let (st, k, theme) = (vx.st, p.k, vx.cx.theme);
        let chip = theme.component_style(kb_domain::view::KIND, "chip");
        let mut looks = card::Looks::new(theme);
        let (b, pitch) = (vx.body, parts::pitch(st, k));
        let (n, more) = parts::fit(b, pitch, vx.feed.rows.len());
        let (gap, bar_h) = (st.padding * k / 2.0, st.rule.width * k);
        let (cw, ch) = (chip.size[0] * k, chip.size[1] * k);
        let line_h = st.body.size * st.body.line_height * k;
        for (i, row) in vx.feed.rows[..n].iter().enumerate() {
            let y = b[1] + i as f32 * pitch;
            let top = y + (pitch - line_h - gap - bar_h) / 2.0;
            let color = row.chip.as_ref().and_then(|c| card::chip_solid(theme, &mut looks, c));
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
            p.text(&row.title, &st.body, x, top, (b[2] - x - tw - gap * 2.0).max(0.0), Align::Start, 1.0);
            if let Some(f) = fraction(row) {
                let by = top + line_h + gap;
                card::pill(p, [b[0], by, b[2], by + bar_h], bar_h / 2.0, st.fill2);
                if let (Some(c), true) = (color, f > 0.0) {
                    card::pill(p, [b[0], by, b[0] + (b[2] - b[0]) * f, by + bar_h], bar_h / 2.0, c);
                }
            }
        }
        if more {
            let y = b[1] + n as f32 * pitch;
            p.text(&parts::more(vx.feed.rows.len() - n), &st.tag, b[0], parts::text_top(&st.tag, k, y, pitch), b[2] - b[0], Align::Start, 1.0);
        }
    }

    fn hits(&self, vx: &Vx) -> Vec<(Rect, Hit)> {
        let (b, pitch) = (vx.body, parts::pitch(vx.st, vx.cx.k));
        let (n, _) = parts::fit(b, pitch, vx.feed.rows.len());
        vx.feed.rows[..n].iter().enumerate().map(|(i, row)| ([b[0], b[1] + i as f32 * pitch, b[2], b[1] + (i + 1) as f32 * pitch], Hit::Focus(row.id))).collect()
    }
}
