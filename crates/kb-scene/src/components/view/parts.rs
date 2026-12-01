//! 画法共用的小块：一行多高、放得下几行、方框、格子里的字。只有版面和几何，颜色字号都取视图的样式。

use kb_domain::{prop::Value, view::{Clock, Row}};
use kb_theme::{FillMode, NodeStyle, TextStyle};

use crate::{
    doodle,
    draw::Rect,
    measure,
    painter::Painter,
    path::{self, polyline},
};

/// 一行的高（主题 band，世界单位 × k）。
pub fn pitch(st: &NodeStyle, k: f32) -> f32 {
    st.band * k
}

/// body 里放得下几行、要不要在最后一行写"还有 N 张"：放不下全部时让出最后一行。
pub fn fit(body: Rect, pitch: f32, total: usize) -> (usize, bool) {
    let room = if pitch > 0.0 { ((body[3] - body[1]) / pitch).floor().max(0.0) as usize } else { 0 };
    if total <= room { (total, false) } else { (room.saturating_sub(1), room > 0) }
}

/// 点亮筛选时没亮的行乘的透明度（主题 `[component.view_dim] opacity`）。
pub fn dim(theme: &kb_theme::Theme) -> f32 {
    theme.component_style(kb_domain::view::KIND, "dim").opacity
}

pub fn more(n: usize) -> String {
    format!("还有 {n} 张")
}

/// 一行文字竖着居中的顶边。
pub fn text_top(ts: &TextStyle, k: f32, y: f32, pitch: f32) -> f32 {
    y + (pitch - ts.size * ts.line_height * k) / 2.0
}

/// 方框的边长（第二档字号 minor.size，同卡片上的清单）。
pub fn box_side(st: &NodeStyle, k: f32) -> f32 {
    st.minor.size * k
}

/// 一个方框，左上角 at：做完的涂实、里面一个纸色的勾（[doodle.checkbox]），没做完的一圈干净的墨线。同卡片上的清单（slots.rs items）。
pub fn check(p: &mut Painter, st: &NodeStyle, at: [f32; 2], done: bool, sub: u32) {
    let (side, sw) = (box_side(st, p.k), st.strike.width * p.k);
    let [x, y] = at;
    if done {
        p.fill(&path::rect([x, y, x + side, y + side], 0.0), st.strike.color, FillMode::Solid);
        if let Some(d) = p.doodles.get("checkbox") {
            let [r, g, b, a] = st.fill.0;
            let paper = [r, g, b, a * p.opacity];
            doodle::paint(p.out, d, [x, y], side, &doodle::Ink { ink: paper, paper, tint: None, width: sw });
        }
    } else {
        let h = sw / 2.0;
        p.line(&path::rect([x + h, y + h, x + side - h, y + side - h], 0.0), st.strike.color, sw, [0.0, 0.0], sub);
    }
}

/// 行和行之间一道细线（sep）。
pub fn sep(p: &mut Painter, st: &NodeStyle, x0: f32, x1: f32, y: f32, sub: u32) {
    if st.sep.width > 0.0 {
        p.line(&polyline(&[[x0, y], [x1, y]], false), st.sep.color, st.sep.width * p.k, [0.0, 0.0], sub);
    }
}

/// 格子里写的字：日期的 T 换成空格，列表用顿号连起来；是非不写字（画方框）。
pub fn text_of(v: &Value) -> String {
    match v {
        Value::Text(s) | Value::Number(s) => s.clone(),
        Value::Date(s) => s.replacen('T', " ", 1),
        Value::Bool(_) => String::new(),
        Value::List(l) => l.join("、"),
    }
}

/// 一个圆圈，左上角 at、边长 side（圆圈样式 `[component.view_ring]`）：做完的涂实、里面一个纸色的勾（[doodle.checkbox]），没做完的一圈墨线。
pub fn ring(p: &mut Painter, ring: &NodeStyle, paper: kb_theme::Rgba, at: [f32; 2], side: f32, done: bool, sub: u32) {
    let [x, y] = at;
    let disc = [x, y, x + side, y + side];
    if done {
        p.fill(&path::rect(disc, side / 2.0), ring.fill, FillMode::Solid);
        p.doodle("checkbox", [x, y], side, paper, paper, None, ring.edge.width * p.k);
    } else {
        let h = ring.edge.width * p.k / 2.0;
        p.line(&path::rect([x + h, y + h, x + side - h, y + side - h], side / 2.0), ring.edge.color, ring.edge.width * p.k, [0.0, 0.0], sub);
    }
}

/// 一行里叫 `name` 的日期属性（`due`、`end`），写法 `YYYY-MM-DD` 或带时刻。
pub fn date_prop<'a>(row: &'a Row, name: &str) -> Option<&'a str> {
    row.props.iter().find_map(|(k, v)| match v {
        Value::Date(s) if k == name => Some(s.as_str()),
        _ => None,
    })
}

/// "YYYY-MM-DDTHH:MM" 的时刻（当天第几分钟）；只有日期就没有。
pub fn minute(s: &str) -> Option<f32> {
    let (h, m) = s.get(11..16)?.split_once(':')?;
    Some((h.parse::<u32>().ok()? * 60 + m.parse::<u32>().ok()?) as f32)
}

/// 一天多少分钟。
pub const DAY: f32 = (24 * 60) as f32;

/// 一段字排出来多宽（屏幕像素）。
pub fn width(s: &str, ts: &TextStyle, k: f32) -> f32 {
    measure::width(s, ts.size, ts.tracking) * k
}

/// 一行字多高（屏幕像素）。
pub fn line_h(ts: &TextStyle, k: f32) -> f32 {
    ts.size * ts.line_height * k
}

/// 今天是窗口里的第几天；窗口里没有今天就没有。三种时间画法（周历、日历、时间线）都问这一个。
pub fn today(c: &Clock) -> Option<usize> {
    let day = c.now.get(..10)?;
    c.days.iter().position(|d| d.date == day)
}

/// 今天那一列（或那一格）垫的亮一点的桌面。
pub fn paint_today(p: &mut Painter, st: &NodeStyle, rect: Rect, radius: f32) {
    super::card::pill(p, rect, radius, st.fill2);
}

/// 日期行里一个日子的字：今天用 body，别的天用 tag。
pub fn day_text(st: &NodeStyle, today: bool) -> TextStyle {
    if today { st.body } else { st.tag }
}

/// 现在线：从 a 到 b 一条细墨线（rule）；`dot` 在 a 端加一个圆点。只画在今天。
pub fn paint_now(p: &mut Painter, st: &NodeStyle, a: [f32; 2], b: [f32; 2], dot: bool) {
    let t = st.rule.width * p.k;
    super::card::pill(p, [a[0] - t / 2.0, a[1] - t / 2.0, b[0] + t / 2.0, b[1] + t / 2.0], t / 2.0, st.rule.color);
    if dot {
        super::card::pill(p, [a[0] - t * 2.0, a[1] - t * 2.0, a[0] + t * 2.0, a[1] + t * 2.0], t * 2.0, st.rule.color);
    }
}
