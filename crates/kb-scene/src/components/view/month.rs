//! 月历画法（design/views.md VW5）：整周铺满的日子格（周一到周日七列、5–6 行，前后补邻月的日子，数字淡一点），
//! 每格左上一个日子（今天是墨色圆，同周历日期行），下面一行一张卡：区域色细条 + 标题；放不下的末行写"还有 N 张"。
//! 月里没有时刻，所以只认 `due` 的日期；拖一张卡到某一格 = `due` 写成那一天（带时刻的卡会丢掉时刻，月格里本来就没有时刻）。
//! 日子、今天都来自 feed 的钟；格子行高和间距在主题 `[week]`（`line`、`gap`），样子取 `[component.view_calendar]` 和 `[component.view_event]`。

use kb_domain::view::{Clock, Row, Show, Span};

use crate::{
    components::Hit,
    draw::{Align, Rect},
    painter::Painter,
};

use super::{card, nav, parts::{self, date_prop, line_h, width}, Drawing, Vx};

pub struct Month;

/// 一行七天（窗口按整周铺满）。
const WEEK: usize = 7;

/// 日子格的几何：七列、`rows` 行，格子区在星期行下面。
struct Grid {
    area: Rect,
    col: f32,
    row: f32,
}

impl Grid {
    fn of(vx: &Vx, c: &Clock) -> Grid {
        let (b, k) = (vx.body, vx.cx.k);
        // 星期行占一行 tag 字的高，再让半个 padding。
        let top = b[1] + line_h(&vx.st.tag, k) + vx.st.padding * k / 2.0;
        let area = [b[0], top, b[2], b[3]];
        Grid { area, col: (area[2] - area[0]) / WEEK as f32, row: (area[3] - area[1]) / (c.days.len() / WEEK) as f32 }
    }

    /// 第 i 天的格子。
    fn cell(&self, i: usize) -> Rect {
        let (x, y) = (self.area[0] + (i % WEEK) as f32 * self.col, self.area[1] + (i / WEEK) as f32 * self.row);
        [x, y, x + self.col, y + self.row]
    }
}

/// 一格里的卡（按 `due` 排，同一刻按标题），第 i 天一份。
fn per_day<'a>(vx: &'a Vx, c: &Clock) -> Vec<Vec<&'a Row>> {
    let mut days: Vec<Vec<&Row>> = vec![Vec::new(); c.days.len()];
    for row in &vx.feed.rows {
        if let Some(due) = date_prop(row, "due")
            && let Some(i) = c.days.iter().position(|d| due.starts_with(&d.date))
        {
            days[i].push(row);
        }
    }
    days.iter_mut().for_each(|d| d.sort_by(|a, b| date_prop(a, "due").cmp(&date_prop(b, "due")).then(a.title.cmp(&b.title))));
    days
}

/// 一格里摆出来的：放得下的卡各自的矩形、放不下的张数（末行写"还有 N 张"）、"还有"那一行的矩形。
struct Cell<'a> {
    day: usize,
    shown: Vec<(&'a Row, Rect)>,
    hidden: usize,
    more: Rect,
}

/// 每一格的摆法：日子数字那一行下面，四周让开 gap，一行 `line` 高。画、报点、找拖着的那张都用它。
fn cells<'a>(vx: &'a Vx, c: &Clock, g: &Grid) -> Vec<Cell<'a>> {
    let (k, w) = (vx.cx.k, &vx.cx.theme.week);
    let (gap, line) = (w.gap * k, w.line * k);
    per_day(vx, c)
        .into_iter()
        .enumerate()
        .map(|(day, rows)| {
            let cell = g.cell(day);
            let area = [cell[0] + gap, cell[1] + gap * 2.0 + line_h(&vx.st.body, k) + gap / 2.0, cell[2] - gap, cell[3] - gap];
            let (n, more) = parts::fit(area, line + gap, rows.len());
            let at = |j: usize| {
                let y = area[1] + j as f32 * (line + gap);
                [area[0], y, area[2], y + line]
            };
            Cell { day, shown: rows[..n].iter().enumerate().map(|(j, r)| (*r, at(j))).collect(), hidden: if more { rows.len() - n } else { 0 }, more: at(n) }
        })
        .collect()
}

impl Drawing for Month {
    fn show(&self) -> Show {
        Show::Calendar
    }

    fn span(&self) -> Option<Span> {
        Some(Span::Month)
    }

    fn build(&self, vx: &Vx, p: &mut Painter) {
        let Some(c) = vx.feed.clock.as_ref() else { return };
        let (st, k, theme) = (vx.st, p.k, vx.cx.theme);
        let (g, gap) = (Grid::of(vx, c), theme.week.gap * k);
        nav::build(vx, c, p);
        let (today, month) = (&c.now[..10], &c.anchor[..7]);
        // 星期行：七个周几，取窗口第一周的名字。
        for (i, d) in c.days[..WEEK].iter().enumerate() {
            p.text(d.name, &st.tag, g.area[0] + i as f32 * g.col + gap * 2.0, vx.body[1], g.col, Align::Start, 1.0);
        }
        // 周与周之间一道细线。
        for r in 0..c.days.len() / WEEK {
            parts::sep(p, st, g.area[0], g.area[2], g.area[1] + r as f32 * g.row, r as u32);
        }
        let mut looks = card::Looks::of(theme, "view_event");
        let (dim, base) = (parts::dim(theme), p.opacity);
        let all = cells(vx, c, &g);
        let held = vx.cx.lift.and_then(|(id, by)| all.iter().flat_map(|c| &c.shown).find(|(r, _)| r.id == id).map(|&(r, rect)| (r, rect, by)));
        let side = line_h(&st.body, k) + gap;
        for cell in &all {
            let (d, rect) = (&c.days[cell.day], g.cell(cell.day));
            let now = d.date == today;
            if now {
                card::pill(p, [rect[0] + gap, rect[1] + gap, rect[0] + gap + side, rect[1] + gap + side], side / 2.0, st.accent);
            }
            let ts = match (now, d.date.starts_with(month)) {
                (true, _) => kb_theme::TextStyle { color: st.edge.color, ..st.body },
                (false, true) => st.body,
                (false, false) => st.tag,
            };
            let num = d.date[8..].trim_start_matches('0');
            let w = width(num, &ts, k);
            p.text(num, &ts, rect[0] + gap + (side - w) / 2.0, rect[1] + gap + (side - line_h(&ts, k)) / 2.0, w + 1.0, Align::Start, 1.0);
            for (row, r) in cell.shown.iter().filter(|(row, _)| held.is_none_or(|(h, ..)| h.id != row.id)) {
                p.opacity = if vx.feed.lit(row) { base } else { base * dim };
                card::line(p, looks.get(card::chip_tint(theme, row).as_deref(), false), row, *r, false);
            }
            p.opacity = base;
            if cell.hidden > 0 {
                p.text(&parts::more(cell.hidden), &st.tag, cell.more[0], cell.more[1] + (cell.more[3] - cell.more[1] - line_h(&st.tag, k)) / 2.0, cell.more[2] - cell.more[0], Align::Start, 1.0);
            }
        }
        // 拖着的那张最后画、浮起，跟着手走。
        if let Some((row, r, by)) = held {
            card::line(p, looks.get(card::chip_tint(theme, row).as_deref(), true), row, [r[0] + by[0], r[1] + by[1], r[2] + by[0], r[3] + by[1]], true);
        }
    }

    fn hits(&self, vx: &Vx) -> Vec<(Rect, Hit)> {
        let Some(c) = vx.feed.clock.as_ref() else { return Vec::new() };
        let g = Grid::of(vx, c);
        let due = vx.feed.field("due");
        // 每格收卡（拖进来 = due 写成那一天），格里的行压在上面。
        let mut out: Vec<(Rect, Hit)> = c.days.iter().enumerate().map(|(i, d)| (g.cell(i), Hit::Drop(vec![(due.to_string(), d.date.clone())]))).collect();
        out.extend(cells(vx, c, &g).iter().flat_map(|c| c.shown.iter().map(|(row, r)| (*r, Hit::Card(row.id)))));
        out.extend(nav::hits(vx));
        out
    }
}
