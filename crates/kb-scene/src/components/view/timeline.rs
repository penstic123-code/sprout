//! 时间线画法（design/views.md VW5）：横轴是窗口里的日子（日期行，挤了就隔几天写一个），今天那一列垫亮、现在一条竖线；
//! 一张卡一条：`due`（开始，带时刻就落在那一刻）到 `end` 一段，没写 `end` 的只是一个点（条只够放标题）。
//! 条一行高，重叠的往下排道（第一条放得下的道）；纵向放不下的末行写"还有 N 张"。样子同周历事件（`[component.view_event]`），
//! 日期行和今天列取 `[component.view_calendar]`，行高、间距在主题 `[week]`。窗口、今天、现在都来自 feed 的钟。
//! 拖一条到某一天 = `due` 写成那一天（整列收卡）；拖条的两头改起止这一版没有（周历的拖法按分钟，横轴的以后再做）。

use kb_domain::view::{Clock, Row, Show};

use crate::{
    components::Hit,
    draw::{Align, Rect},
    painter::Painter,
    path::polyline,
};

use super::{card, nav, parts::{self, date_prop, line_h, minute, width}, Drawing, Vx};

pub struct Timeline;

struct Grid {
    area: Rect,
    col: f32,
}

impl Grid {
    fn of(vx: &Vx, c: &Clock) -> Grid {
        let (b, k) = (vx.body, vx.cx.k);
        let area = [b[0], b[1] + vx.st.band * k, b[2], b[3]];
        Grid { area, col: (area[2] - area[0]) / c.days.len() as f32 }
    }

    /// 第 day 天（带小数 = 当天走了几分之几）的横坐标。
    fn x(&self, day: f32) -> f32 {
        self.area[0] + day * self.col
    }
}

/// 一条：卡、横向范围、第几道。
struct Item<'a> {
    row: &'a Row,
    x: [f32; 2],
    lane: usize,
}

/// 日期（可带时刻）在窗口里的位置，单位是天；晚于窗口的算窗口末尾。
fn pos(date: &str, c: &Clock) -> Option<f32> {
    match c.days.iter().position(|d| date.starts_with(&d.date)) {
        Some(i) => Some(i as f32 + minute(date).unwrap_or(0.0) / parts::DAY),
        None => (date[..10] > c.days[c.days.len() - 1].date[..]).then_some(c.days.len() as f32),
    }
}

/// 窗口里的条：先按开始排，每条放进第一条空着的道（道里上一条结束 + 间距 ≤ 这条的开始）。
fn items<'a>(vx: &'a Vx, c: &Clock, g: &Grid) -> Vec<Item<'a>> {
    let (k, w, es) = (vx.cx.k, &vx.cx.theme.week, vx.cx.theme.component_style(kb_domain::view::KIND, "view_event"));
    let mut out: Vec<Item> = vx
        .feed
        .rows
        .iter()
        .filter_map(|row| {
            let x0 = g.x(pos(date_prop(row, "due")?, c).filter(|d| *d < c.days.len() as f32)?);
            let end = date_prop(row, "end").and_then(|e| pos(e, c)).map_or(x0, |d| g.x(d));
            // 点或太短的条至少放得下标题（细条 + 左右各留的空）。
            let least = width(&row.title, &es.title, k) + es.padding * k * 2.0 + es.lead.width * k;
            Some(Item { row, x: [x0, end.max(x0 + least).min(g.area[2])], lane: 0 })
        })
        .collect();
    out.sort_by(|a, b| a.x[0].total_cmp(&b.x[0]).then(a.row.title.cmp(&b.row.title)));
    let mut ends: Vec<f32> = Vec::new();
    for it in &mut out {
        it.lane = ends.iter().position(|e| *e + w.gap * k <= it.x[0]).unwrap_or_else(|| {
            ends.push(0.0);
            ends.len() - 1
        });
        ends[it.lane] = it.x[1];
    }
    out
}

/// 道 i 的竖向范围。
fn lane(g: &Grid, w: &kb_theme::WeekRule, k: f32, i: usize) -> [f32; 2] {
    let y = g.area[1] + i as f32 * (w.line + w.gap) * k;
    [y, y + w.line * k]
}

/// 放得下几道、有没有"还有 N 张"那一行。
fn fit(vx: &Vx, g: &Grid, items: &[Item]) -> (usize, bool) {
    let (k, w) = (vx.cx.k, &vx.cx.theme.week);
    parts::fit(g.area, (w.line + w.gap) * k, items.iter().map(|i| i.lane + 1).max().unwrap_or(0))
}

impl Drawing for Timeline {
    fn show(&self) -> Show {
        Show::Timeline
    }

    fn build(&self, vx: &Vx, p: &mut Painter) {
        let Some(c) = vx.feed.clock.as_ref() else { return };
        let (st, k, theme) = (vx.st, p.k, vx.cx.theme);
        let (w, g) = (&theme.week, Grid::of(vx, c));
        nav::build(vx, c, p);
        let today = c.days.iter().position(|d| d.date == c.now[..10]);
        if let Some(i) = today {
            card::pill(p, [g.x(i as f32), vx.body[1], g.x(i as f32 + 1.0), vx.body[3]], w.col_radius * k, st.fill2);
        }
        // 日期行：每隔几天写一个日子（列窄了放不下就隔着写），一周的头上一道竖线。
        let widest = width("30", &st.body, k) + w.gap * k * 2.0;
        let step = (widest / g.col).ceil().max(1.0) as usize;
        for (i, d) in c.days.iter().enumerate() {
            if i > 0 && i % 7 == 0 {
                p.line(&polyline(&[[g.x(i as f32), vx.body[1]], [g.x(i as f32), vx.body[3]]], false), st.sep.color, st.sep.width * k, [0.0, 0.0], i as u32);
            }
            if i % step == 0 {
                let ts = if Some(i) == today { kb_theme::TextStyle { color: st.rule.color, ..st.body } } else { st.tag };
                let num = d.date[8..].trim_start_matches('0');
                p.text(num, &ts, g.x(i as f32) + w.gap * k, vx.body[1] + (st.band * k - line_h(&ts, k)) / 2.0, g.col * step as f32, Align::Start, 1.0);
            }
        }
        let its = items(vx, c, &g);
        let (shown, more) = fit(vx, &g, &its);
        let mut looks = card::Looks::of(theme, "view_event");
        let (dim, base) = (parts::dim(theme), p.opacity);
        let rect = |it: &Item| {
            let y = lane(&g, w, k, it.lane);
            [it.x[0], y[0], it.x[1], y[1]]
        };
        let held = vx.cx.lift.and_then(|(id, by)| its.iter().find(|i| i.row.id == id).map(|i| (i, by)));
        for it in its.iter().filter(|i| i.lane < shown && held.is_none_or(|(h, _)| h.row.id != i.row.id)) {
            p.opacity = if vx.feed.lit(it.row) { base } else { base * dim };
            card::line(p, looks.get(card::chip_tint(theme, it.row).as_deref(), false), it.row, rect(it), true);
        }
        p.opacity = base;
        if more {
            let hidden = its.iter().filter(|i| i.lane >= shown).count();
            let y = lane(&g, w, k, shown);
            p.text(&parts::more(hidden), &st.tag, g.area[0], y[0] + (y[1] - y[0] - line_h(&st.tag, k)) / 2.0, g.area[2] - g.area[0], Align::Start, 1.0);
        }
        // 现在：只在今天，一条竖的细墨线。
        if let (Some(i), Some(m)) = (today, minute(&c.now)) {
            let (x, t) = (g.x(i as f32 + m / parts::DAY), st.rule.width * k);
            card::pill(p, [x - t / 2.0, vx.body[1], x + t / 2.0, vx.body[3]], t / 2.0, st.rule.color);
        }
        if let Some((it, by)) = held {
            let r = rect(it);
            card::line(p, looks.get(card::chip_tint(theme, it.row).as_deref(), true), it.row, [r[0] + by[0], r[1] + by[1], r[2] + by[0], r[3] + by[1]], true);
        }
    }

    fn hits(&self, vx: &Vx) -> Vec<(Rect, Hit)> {
        let Some(c) = vx.feed.clock.as_ref() else { return Vec::new() };
        let (k, w, g) = (vx.cx.k, &vx.cx.theme.week, Grid::of(vx, c));
        let due = vx.feed.field("due");
        // 每一天的整列收卡（拖进来 = due 写成那一天），条压在上面。
        let mut out: Vec<(Rect, Hit)> = c.days.iter().enumerate().map(|(i, d)| ([g.x(i as f32), g.area[1], g.x(i as f32 + 1.0), g.area[3]], Hit::Drop(vec![(due.to_string(), d.date.clone())]))).collect();
        let its = items(vx, c, &g);
        let (shown, _) = fit(vx, &g, &its);
        out.extend(its.iter().filter(|i| i.lane < shown).map(|it| {
            let y = lane(&g, w, k, it.lane);
            ([it.x[0], y[0], it.x[1], y[1]], Hit::Card(it.row.id))
        }));
        out.extend(nav::hits(vx));
        out
    }
}
