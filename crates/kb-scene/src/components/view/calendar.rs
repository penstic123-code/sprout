//! 周历画法（design/views.md VW5、ui-redesign.md「日程规矩」周历）：一屏一周，整点横线，今天那一列垫亮一点的桌面，
//! 日期行里今天的日子是一枚墨色圆，现在线只画在今天；事件 = `due`（开始，带时刻）到 `end`（没写就取默认时长），画成同卡材质的块，
//! 左边一条区域色细条；矮了并成一行，一天里重叠的错开叠放（后开始的压在上面）。没带时刻的卡不画（不是事件）。
//! 周几、本周七天、现在都来自 feed 的钟（kb-scene 不读本机钟）；时段、吸附、默认时长在主题 `[week]`。
//!
//! 拖：拖整块（跨天、吸 15 分钟）和拖底边都用同一个函数 `shifted` 算落在哪，画的预览和松手写的是同一个值（松手发 `Hit::Drop`）；
//! 待安排的卡拖进格子由 `Slots` 按指针换成日期和时刻。月、日视图以后是这个文件的兄弟（同一份格子几何，换列数和跨度）。

use kb_domain::{prop::Value, view::{Clock, Row, Show}};
use kb_theme::WeekRule;

use crate::{
    components::Hit,
    draw::{Align, Rect},
    measure,
    painter::Painter,
    path::polyline,
};

use super::{card, Drawing, Vx};

pub struct Calendar;

/// 分钟（当天第几分钟）→ "HH:MM"。
fn clock(m: f32) -> String {
    let m = m.round() as u32;
    format!("{:02}:{:02}", m / 60, m % 60)
}

/// frontmatter 的写法（同 `Value::Date` 带时刻）。
fn stamp(date: &str, m: f32) -> String {
    format!("{date}T{}", clock(m))
}

fn snap(m: f32, step: f32) -> f32 {
    (m / step).round() * step
}

/// 时间格子：拖着一张没有时间的卡在这里松手，按指针处换成日期和时刻（居中放一个默认时长的块）。
#[derive(Clone, Debug, PartialEq)]
pub struct Slots {
    /// 格子区（屏幕像素，不含日期行和左栏）。
    pub area: Rect,
    /// 每一列的日期，从左到右。
    pub days: Vec<String>,
    /// 格子区顶边是当天第几分钟、一分钟几个像素。
    pub from: f32,
    pub px: f32,
    pub snap: f32,
    pub len: f32,
    /// 写成哪两个属性：开始、结束（卡上真实的名字）。
    pub keys: [String; 2],
}

impl Slots {
    pub fn props(&self, p: [f32; 2]) -> Vec<(String, String)> {
        let col = (self.area[2] - self.area[0]) / self.days.len() as f32;
        let d = (((p[0] - self.area[0]) / col).floor().max(0.0) as usize).min(self.days.len() - 1);
        let to = self.from + (self.area[3] - self.area[1]) / self.px;
        let s = snap(self.from + (p[1] - self.area[1]) / self.px - self.len / 2.0, self.snap).clamp(self.from, (to - self.len).max(self.from));
        vec![(self.keys[0].clone(), stamp(&self.days[d], s)), (self.keys[1].clone(), stamp(&self.days[d], s + self.len))]
    }
}

/// 格子区的几何（屏幕像素）：画和点用同一份。
struct Grid {
    area: Rect,
    col: f32,
    /// 一分钟几个像素。
    px: f32,
    /// 看得见的时段（当天第几分钟）。
    from: f32,
    to: f32,
}

impl Grid {
    fn of(vx: &Vx, w: &WeekRule) -> Grid {
        let (b, k) = (vx.body, vx.cx.k);
        // 日期行下面、整个格子区上下各留半个 padding，首尾的钟点字不被裁。
        let (top, pad) = (b[1] + vx.st.band * k, vx.st.padding * k / 2.0);
        let area = [b[0] + w.gutter * k, top + pad, b[2], b[3] - pad];
        let (from, to) = (w.hours[0] * 60.0, w.hours[1] * 60.0);
        Grid { area, col: (area[2] - area[0]) / 7.0, px: (area[3] - area[1]) / (to - from), from, to }
    }

    fn y(&self, m: f32) -> f32 {
        self.area[1] + (m - self.from) * self.px
    }

    fn x(&self, day: f32) -> f32 {
        self.area[0] + day * self.col
    }
}

struct Ev<'a> {
    row: &'a Row,
    day: usize,
    s: f32,
    e: f32,
    lane: usize,
    lanes: usize,
}

fn date_prop<'a>(row: &'a Row, name: &str) -> Option<&'a str> {
    row.props.iter().find_map(|(k, v)| match v {
        Value::Date(s) if k == name => Some(s.as_str()),
        _ => None,
    })
}

/// "YYYY-MM-DDTHH:MM" 的时刻（当天第几分钟）；只有日期就没有。
fn minute(s: &str) -> Option<f32> {
    let (h, m) = s.get(11..16)?.split_once(':')?;
    Some((h.parse::<u32>().ok()? * 60 + m.parse::<u32>().ok()?) as f32)
}

/// 本周里有时刻的行，按一天里重叠的分簇排道：簇里按开始时间依次放进第一条空着的道，簇宽 = 道数。
fn events<'a>(rows: &'a [Row], clock: &Clock, g: &Grid, w: &WeekRule) -> Vec<Ev<'a>> {
    let mut out: Vec<Ev> = rows
        .iter()
        .filter_map(|row| {
            let due = date_prop(row, "due")?;
            let day = clock.days.iter().position(|d| due.starts_with(&d.date))?;
            let s = minute(due)?.clamp(g.from, g.to - w.snap);
            let e = date_prop(row, "end").filter(|e| e.starts_with(&due[..10])).and_then(minute).unwrap_or(s + w.len);
            Some(Ev { row, day, s, e: e.clamp(s + w.snap, g.to), lane: 0, lanes: 1 })
        })
        .collect();
    out.sort_by(|a, b| a.day.cmp(&b.day).then(a.s.total_cmp(&b.s)).then(b.e.total_cmp(&a.e)));
    let mut i = 0;
    while i < out.len() {
        // 一簇：同一天里一路重叠下去的。
        let (mut ends, mut end, mut j) = (Vec::<f32>::new(), f32::MIN, i);
        while j < out.len() && out[j].day == out[i].day && (j == i || out[j].s < end) {
            let lane = ends.iter().position(|e| *e <= out[j].s).unwrap_or_else(|| {
                ends.push(0.0);
                ends.len() - 1
            });
            ends[lane] = out[j].e;
            out[j].lane = lane;
            end = end.max(out[j].e);
            j += 1;
        }
        out[i..j].iter_mut().for_each(|e| e.lanes = ends.len());
        i = j;
    }
    out
}

/// 拖着一个事件时它落在哪（列、开始、结束）：`grip` 是拖底边（只改结束），否则整块挪（跨天、吸分钟、不出时段）。
fn shifted(ev: &Ev, by: [f32; 2], grip: bool, g: &Grid, w: &WeekRule) -> (usize, f32, f32) {
    let dm = by[1] / g.px;
    if grip {
        return (ev.day, ev.s, snap(ev.e + dm, w.snap).clamp(ev.s + w.snap, g.to));
    }
    let len = ev.e - ev.s;
    let s = snap(ev.s + dm, w.snap).clamp(g.from, g.to - len);
    ((ev.day as f32 + by[0] / g.col).round().clamp(0.0, 6.0) as usize, s, s + len)
}

/// 一个事件块的矩形：同簇的错开叠放，第 k 道左边让出 k / (道数 + 1) 列宽，后开始的压在上面。
fn rect(g: &Grid, w: &WeekRule, k: f32, (day, s, e): (usize, f32, f32), lane: usize, lanes: usize) -> Rect {
    let gap = w.gap * k;
    [g.x(day as f32 + lane as f32 / (lanes + 1) as f32) + gap, g.y(s) + gap / 2.0, g.x(day as f32 + 1.0) - gap, g.y(e) - gap / 2.0]
}

fn tint(row: &Row) -> Option<&str> {
    row.chip.as_ref().and_then(|c| c.tint.as_deref())
}

/// 正拖着的事件：（它、挪了多少）。
fn held<'a, 'e>(vx: &Vx, evs: &'e [Ev<'a>]) -> Option<(&'e Ev<'a>, [f32; 2])> {
    vx.cx.lift.and_then(|(id, by)| evs.iter().find(|e| e.row.id == id).map(|e| (e, by)))
}

fn width(s: &str, ts: &kb_theme::TextStyle, k: f32) -> f32 {
    measure::width(s, ts.size, ts.tracking) * k
}

fn line_h(ts: &kb_theme::TextStyle, k: f32) -> f32 {
    ts.size * ts.line_height * k
}

impl Calendar {
    /// 日期行：每列一个日子（今天是墨色圆）加周几。
    fn head(vx: &Vx, p: &mut Painter, g: &Grid, c: &Clock, today: &str) {
        let (st, k, b) = (vx.st, p.k, vx.body);
        let band = [b[1], b[1] + st.band * k];
        let side = st.band * k * 5.0 / 8.0;
        let cy = (band[0] + band[1]) / 2.0;
        let gap = vx.cx.theme.week.gap * k * 2.0;
        for (i, d) in c.days.iter().enumerate() {
            let x = g.x(i as f32) + gap;
            let (num, now) = (d.date[8..].trim_start_matches('0'), d.date == today);
            let on = kb_theme::TextStyle { color: st.edge.color, ..st.body };
            let ts = if now { &on } else { &st.body };
            if now {
                card::pill(p, [x, cy - side / 2.0, x + side, cy + side / 2.0], side / 2.0, st.accent);
            }
            let w = width(num, ts, k);
            p.text(num, ts, x + (side - w) / 2.0, cy - line_h(ts, k) / 2.0, w + 1.0, Align::Start, 1.0);
            let tag = if now { kb_theme::TextStyle { color: st.body.color, ..st.tag } } else { st.tag };
            p.text(d.name, &tag, x + side + gap / 2.0, cy - line_h(&tag, k) / 2.0, g.col - side - gap * 1.5, Align::Start, 1.0);
        }
    }

    fn event(p: &mut Painter, st: &kb_theme::NodeStyle, row: &Row, r: Rect, (s, e): (f32, f32), short: f32) {
        let k = p.k;
        crate::sheet::paint(p, r, st, st.fill);
        let (pad, strip) = (st.padding * k, st.lead.width * k);
        let bar = r[0] + pad;
        card::pill(p, [bar, r[1] + pad * 0.75, bar + strip, r[3] - pad * 0.75], strip / 2.0, st.lead.color);
        let x = bar + strip + pad * 0.6;
        let room = (r[2] - x - pad).max(0.0);
        let time = format!("{}–{}", clock(s), clock(e));
        if r[3] - r[1] < short * k {
            // 矮块：一行，标题后面接着时间；一行自然居中。
            let y = (r[1] + r[3] - line_h(&st.title, k)) / 2.0;
            let used = width(&row.title, &st.title, k).min(room);
            p.text(&row.title, &st.title, x, y, room, Align::Start, 1.0);
            p.text(&time, &st.tag, x + used + pad * 0.75, (r[1] + r[3] - line_h(&st.tag, k)) / 2.0, (room - used - pad * 0.75).max(0.0), Align::Start, 1.0);
        } else {
            p.text(&row.title, &st.title, x, r[1] + pad / 2.0, room, Align::Start, 1.0);
            p.text(&time, &st.tag, x, r[1] + pad / 2.0 + line_h(&st.title, k), room, Align::Start, 1.0);
        }
    }
}

impl Drawing for Calendar {
    fn show(&self) -> Show {
        Show::Calendar
    }

    fn build(&self, vx: &Vx, p: &mut Painter) {
        let Some(c) = vx.feed.clock.as_ref() else { return };
        let (st, k, theme) = (vx.st, p.k, vx.cx.theme);
        let w = &theme.week;
        let g = Grid::of(vx, w);
        let (now_day, now_min) = (&c.now[..10], minute(&c.now).unwrap_or(0.0));
        let today = c.days.iter().position(|d| d.date == now_day);
        // 今天那一列垫一块亮一点的桌面，从日期行顶到格子区底。
        if let Some(i) = today {
            card::pill(p, [g.x(i as f32), vx.body[1], g.x(i as f32 + 1.0), vx.body[3]], w.col_radius * k, st.fill2);
        }
        Self::head(vx, p, &g, c, now_day);
        // 整点横线和左栏的钟点；现在的时间签前后的钟点让开。
        let live = today.filter(|_| (g.from..=g.to).contains(&now_min)).map(|_| g.y(now_min));
        let th = line_h(&st.minor, k);
        for h in (w.hours[0] as u32)..=(w.hours[1] as u32) {
            let y = g.y(h as f32 * 60.0);
            p.line(&polyline(&[[g.area[0], y], [g.area[2], y]], false), st.sep.color, st.sep.width * k, [0.0, 0.0], h);
            if live.is_none_or(|ny| (ny - y).abs() > th * 1.5) {
                let label = clock(h as f32 * 60.0);
                let lw = width(&label, &st.minor, k);
                p.text(&label, &st.minor, g.area[0] - w.gap * k * 4.0 - lw, y - th / 2.0, lw + 1.0, Align::Start, 1.0);
            }
        }
        let mut looks = card::Looks::of(theme, "view_event");
        let evs = events(&vx.feed.rows, c, &g, w);
        let held = held(vx, &evs);
        let dim = super::parts::dim(theme);
        let base = p.opacity;
        for ev in evs.iter().filter(|e| held.is_none_or(|(h, _)| h.row.id != e.row.id)) {
            p.opacity = if vx.feed.lit(ev.row) { base } else { base * dim };
            let es = looks.get(tint(ev.row), false);
            Self::event(p, es, ev.row, rect(&g, w, k, (ev.day, ev.s, ev.e), ev.lane, ev.lanes), (ev.s, ev.e), w.short);
        }
        p.opacity = base;
        // 现在线：只在今天，一条细墨线加左头一个圆点；左栏里一枚墨色时间签。
        if let (Some(i), Some(y)) = (today, live) {
            let t = st.rule.width * k;
            card::pill(p, [g.x(i as f32), y - t / 2.0, g.x(i as f32 + 1.0), y + t / 2.0], t / 2.0, st.rule.color);
            card::pill(p, [g.x(i as f32) - t * 2.0, y - t * 2.0, g.x(i as f32) + t * 2.0, y + t * 2.0], t * 2.0, st.rule.color);
            let label = clock(now_min);
            let (lw, pad) = (width(&label, &st.minor, k), w.gap * k * 2.0);
            let right = g.area[0] - w.gap * k * 2.0;
            card::pill(p, [right - lw - pad * 2.0, y - th / 2.0 - pad / 2.0, right, y + th / 2.0 + pad / 2.0], th, st.accent);
            let on = kb_theme::TextStyle { color: st.edge.color, ..st.minor };
            p.text(&label, &on, right - lw - pad, y - th / 2.0, lw + 1.0, Align::Start, 1.0);
        }
        // 拖着的那块最后画、浮起，按落下的样子（吸好的分钟、列）。
        if let Some((ev, by)) = held {
            let to = shifted(ev, by, vx.cx.grip, &g, w);
            let es = looks.get(tint(ev.row), true);
            Self::event(p, es, ev.row, rect(&g, w, k, to, 0, 1), (to.1, to.2), w.short);
        }
    }

    fn hits(&self, vx: &Vx) -> Vec<(Rect, Hit)> {
        let Some(c) = vx.feed.clock.as_ref() else { return Vec::new() };
        let (k, w) = (vx.cx.k, &vx.cx.theme.week);
        let g = Grid::of(vx, w);
        let evs = events(&vx.feed.rows, c, &g, w);
        let keys = [vx.feed.field("due").to_string(), vx.feed.field("end").to_string()];
        // 拖着事件：整个格子区收"落成这样"（和预览同一个值）；否则按指针处换成时刻（待安排的卡拖进来）。
        let area = match held(vx, &evs) {
            Some((ev, by)) => {
                let (day, s, e) = shifted(ev, by, vx.cx.grip, &g, w);
                let date = &c.days[day].date;
                let props = if vx.cx.grip { vec![(keys[1].clone(), stamp(date, e))] } else { vec![(keys[0].clone(), stamp(date, s)), (keys[1].clone(), stamp(date, e))] };
                Hit::Drop(props)
            }
            None => Hit::Slots(Slots { area: g.area, days: c.days.iter().map(|d| d.date.clone()).collect(), from: g.from, px: g.px, snap: w.snap, len: w.len, keys }),
        };
        let mut out = vec![(g.area, area)];
        for ev in &evs {
            let r = rect(&g, w, k, (ev.day, ev.s, ev.e), ev.lane, ev.lanes);
            out.push((r, Hit::Card(ev.row.id)));
            out.push(([r[0], r[3] - w.grip * k, r[2], r[3]], Hit::Grip(ev.row.id)));
        }
        out
    }
}

#[cfg(test)]
mod tests {
    use kb_domain::view::Day;

    use super::*;

    const W: WeekRule = WeekRule { hours: [8.0, 22.0], snap: 15.0, len: 60.0, gutter: 52.0, gap: 3.0, grip: 8.0, short: 38.0, col_radius: 12.0 };

    fn grid() -> Grid {
        // 一分钟 1 像素、一列 100 像素。
        let (w, h) = (700.0, 840.0);
        Grid { area: [0.0, 0.0, w, h], col: 100.0, px: 1.0, from: 480.0, to: 1320.0 }
    }

    fn row(due: &str, end: &str) -> Row {
        Row { props: vec![("due".into(), Value::Date(due.into())), ("end".into(), Value::Date(end.into()))], ..Row::default() }
    }

    #[test]
    fn slots_snap_to_quarter_hours_and_centre_the_block() {
        let (w, h) = (700.0, 840.0);
        let s = Slots { area: [0.0, 0.0, w, h], days: (0..7).map(|i| format!("2026-11-{}", 23 + i)).collect(), from: 480.0, px: 1.0, snap: 15.0, len: 60.0, keys: ["due".into(), "end".into()] };
        // 第 3 列（周四）、指针在 13:40（y = 340 分钟后）：块居中 → 13:10 取整到 13:15。
        let p = s.props([350.0, 340.0]);
        assert_eq!(p, vec![("due".into(), "2026-11-26T13:15".into()), ("end".into(), "2026-11-26T14:15".into())]);
    }

    #[test]
    fn overlapping_events_get_lanes_and_resize_keeps_the_minimum() {
        let clock = Clock { days: (0..7).map(|i| Day { date: format!("2026-11-{}", 23 + i), name: "周" }).collect(), now: "2026-11-26T15:40".into() };
        let rows = [row("2026-11-26T13:00", "2026-11-26T14:30"), row("2026-11-26T14:00", "2026-11-26T15:00"), row("2026-11-26T16:00", "2026-11-26T17:00")];
        let g = grid();
        let evs = events(&rows, &clock, &g, &W);
        assert_eq!([(evs[0].lane, evs[0].lanes), (evs[1].lane, evs[1].lanes), (evs[2].lane, evs[2].lanes)], [(0, 2), (1, 2), (0, 1)]);
        // 底边拖到开始之前：结束不小于开始 + 一个吸附步长。
        assert_eq!(shifted(&evs[0], [0.0, -500.0], true, &g, &W), (3, 780.0, 795.0));
    }
}
