//! 热力图（一列一周、周一在上，最后一列排到今天；每月 1 号所在的列顶上标月份）。
//! 格子怎么排只有 `cells` 这一份：个人页记录卡（kb-app me_page.rs）和页面 / 白板上的热力图块都用它。
//! 几档深浅、几周、格缝是 `[ui.me]`，每档的样子是 `[ui.me_cell*]`。

use kb_domain::view::{Feed, Heat, Show};

use crate::{
    components::Hit,
    draw::{Align, Rect},
    measure,
    painter::Painter,
};

use super::{card, Drawing, Vx};

/// 一个格子：屏幕矩形、第几档深浅、是不是今天。
pub struct Cell {
    pub rect: Rect,
    pub level: usize,
    pub now: bool,
}

/// 一天 n 张算第几档深浅：levels 是第 1–4 档的门槛（[ui.me] levels），0 张是第 0 档。
pub fn level(n: u64, levels: &[f32; 4]) -> usize {
    levels.iter().filter(|&&t| n as f32 >= t).count()
}

/// 左上角在 at、边长 cell、缝 gap 的 weeks 列格子；返回格子和月份标（那一列的左边 x，几月）。
pub fn cells(heat: &Heat, at: [f32; 2], cell: f32, gap: f32, weeks: usize, levels: &[f32; 4]) -> (Vec<Cell>, Vec<(f32, u32)>) {
    let (mut out, mut months) = (Vec::new(), Vec::new());
    for c in 0..weeks {
        let x = at[0] + c as f32 * (cell + gap);
        for r in 0..7 {
            let Some(back) = ((weeks - 1 - c) * 7 + heat.weekday).checked_sub(r) else { continue };
            let n = heat.days.len().checked_sub(1 + back).map_or(0, |i| heat.days[i]);
            let y = at[1] + r as f32 * (cell + gap);
            out.push(Cell { rect: [x, y, x + cell, y + cell], level: level(n, levels), now: back == 0 });
            if let Some(&(_, month)) = heat.months.iter().find(|(b, _)| *b == back) {
                months.push((x, month));
            }
        }
    }
    (out, months)
}

/// 一列几天。
const WEEK: u8 = 7;

pub struct Heatmap;

impl Drawing for Heatmap {
    fn show(&self) -> Show {
        Show::Heatmap
    }

    /// 块名后面是这些天里新建了几张。
    fn count(&self, feed: &Feed) -> usize {
        feed.heat.as_ref().map_or(0, |h| h.days.iter().sum::<u64>() as usize)
    }

    /// 格子大小由块高定（7 行放得下）、最多一年；宽里放得下几周就画几周：窄块看近几个月，不把格子压扁。
    fn paint(&self, vx: &Vx, p: &mut Painter, _hits: &mut Vec<(Rect, Hit)>) {
        let Some(heat) = &vx.feed.heat else { return };
        let (me, theme, k, b) = (&vx.cx.theme.ui.me, vx.cx.theme, p.k, vx.body);
        let (gap, label) = (me.cell_gap * k, vx.st.tag.size * vx.st.tag.line_height * k);
        let top = b[1] + label + gap;
        let by_h = (b[3] - top - f32::from(WEEK - 1) * gap) / f32::from(WEEK);
        if by_h <= 0.0 {
            return;
        }
        let weeks = (((b[2] - b[0] + gap) / (by_h + gap)).floor() as usize).clamp(1, me.weeks as usize);
        let cell = by_h.min((b[2] - b[0] - (weeks as f32 - 1.0) * gap) / weeks as f32);
        let x0 = (b[0] + b[2] - weeks as f32 * (cell + gap) + gap) / 2.0;
        let (cells, months) = cells(heat, [x0, top], cell, gap, weeks, &me.levels);
        let looks: Vec<_> = ["0", "1", "2", "3", "4"].iter().map(|l| theme.ui_style("me_cell", &[l])).collect();
        let now = theme.ui_style("me_cell", &["0", "now"]);
        for c in cells {
            let s = &looks[c.level];
            // 今天：底下垫一块大一圈的墨，露出来的边就是圈。
            if c.now {
                let g = now.ring.width * k;
                card::pill(p, [c.rect[0] - g, c.rect[1] - g, c.rect[2] + g, c.rect[3] + g], s.radius * k + g, now.ring.color);
            }
            card::pill(p, c.rect, s.radius * k, s.fill);
        }
        // 窄块里几个月的标签会撞在一起：前一个标签的右边还没过，这个月就不标。
        let mut free = f32::MIN;
        for (x, month) in months {
            let text = format!("{month} 月");
            if x < free {
                continue;
            }
            p.text(&text, &vx.st.tag, x, b[1], b[2] - x, Align::Start, 1.0);
            free = x + measure::width(&text, vx.st.tag.size, vx.st.tag.tracking) * k + gap;
        }
    }
}
