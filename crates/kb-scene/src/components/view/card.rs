//! 视图里的小卡（看板一列里的卡、四象限的卡、目标树的一个节点；ui-redesign.md「日程规矩」短期卡）：白面 + 目标色细条 + 标题，
//! 第二行是所属目标的小签（目标树里不要：父子已经由线连着）、截止时间、目标自己的进度"3/5"；都没有就只剩标题。
//! 宽看内容，不超过样式的 size[0]。细条的颜色：卡本身是目标就用它自己的颜色，否则用所属目标的。
//! 样子是主题 `[component.view_card]`（拖起来盖 `[component.view_lift]`），目标的色板写进 tint，
//! 细条和小签的 "@solid" "@soft" 就取那个目标的颜色（同区域色）。只管一张卡的版面和画法，摆在哪由画法定。

use kb_domain::view::{Chip, Row};
use kb_theme::{NodePatch, NodeStyle, TextStyle, Theme};

use crate::{
    draw::{Align, Prim, Rect},
    measure,
    painter::Painter,
    path::polyline,
    sheet,
};

use super::parts;

/// 卡的样式，按（目标色板、拖没拖起来）各合一次：一帧里同一种只合一回。
pub struct Looks<'a> {
    theme: &'a Theme,
    /// 在 `[component.view]` 上盖哪一份：`component_style` 同一套后缀（小卡 "card"，周历事件 "event"），全名是 `view_<后缀>`。
    name: String,
    cache: Vec<(Option<String>, bool, NodeStyle)>,
}

impl<'a> Looks<'a> {
    pub fn new(theme: &'a Theme) -> Self {
        Self::of(theme, "card")
    }

    pub fn of(theme: &'a Theme, suffix: &str) -> Self {
        Looks { theme, name: format!("{}_{suffix}", kb_domain::view::KIND), cache: Vec::new() }
    }

    pub fn get(&mut self, tint: Option<&str>, lifted: bool) -> &NodeStyle {
        let at = match self.cache.iter().position(|(t, l, _)| t.as_deref() == tint && *l == lifted) {
            Some(i) => i,
            None => {
                let c = &self.theme.component;
                let own = NodePatch { tint: tint.map(str::to_string), ..NodePatch::default() };
                let layers = [c.get(kb_domain::view::KIND), c.get(&self.name), lifted.then(|| c.get("view_lift")).flatten(), Some(&own)];
                self.cache.push((tint.map(str::to_string), lifted, self.theme.resolve(layers.into_iter().flatten())));
                self.cache.len() - 1
            }
        };
        &self.cache[at].2
    }
}

fn tint(row: &Row) -> Option<&str> {
    row.level.as_ref().and_then(|l| l.tint.as_deref()).or_else(|| row.goal.as_ref().and_then(|g| g.tint.as_deref()))
}

/// 目标的进度"做完 / 一共"；下面没有带 done 的卡就不写。
fn tally(row: &Row) -> Option<String> {
    row.level.as_ref().filter(|l| l.total > 0).map(|l| format!("{}/{}", l.done, l.total))
}

/// 第二行的小签：chip = false 时不画（目标树）。
fn chip(row: &Row, chip: bool) -> Option<&kb_domain::view::Goal> {
    row.goal.as_ref().filter(|_| chip)
}

fn due(row: &Row) -> Option<String> {
    row.prop("due").map(parts::text_of)
}

/// 版面里的几个数（屏幕像素）：四边、细条、第二行。
struct Metrics {
    pad: f32,
    /// 细条左边离卡左边、字离细条右边都是这么远。
    inset: f32,
    strip: f32,
    title_h: f32,
    meta_h: f32,
    gap: f32,
    /// 细条离卡上下边。
    lead_pad: f32,
}

fn metrics(st: &NodeStyle, k: f32) -> Metrics {
    let pad = st.padding * k;
    Metrics { pad, inset: st.inset * k, strip: st.lead.width * k, title_h: st.title.size * st.title.line_height * k, meta_h: st.tag.size * st.tag.line_height * k, gap: st.gap * k, lead_pad: st.lead_pad * k }
}

/// 字从哪里起（离卡左边）：有目标色细条时让出细条。
fn text_x(row: &Row, m: &Metrics) -> f32 {
    if tint(row).is_some() { m.inset * 2.0 + m.strip } else { m.pad }
}

/// 第二行要写的：小签、截止时间、进度。
fn meta(row: &Row, with_chip: bool) -> (Option<&kb_domain::view::Goal>, Option<String>) {
    let tail = [due(row), tally(row)].into_iter().flatten().collect::<Vec<_>>();
    (chip(row, with_chip), (!tail.is_empty()).then(|| tail.join("  ")))
}

/// 左边的圈（`[component.view_ring]`，和待办行同一个）：边长、和字之间的空；没圈就是 0。
fn ring_room(theme: &Theme, k: f32, m: &Metrics, tick: bool) -> f32 {
    if tick { theme.component_style(kb_domain::view::KIND, "ring").size[0] * k + m.inset } else { 0.0 }
}

/// 标题在 room（屏幕像素）里要几行：放得下一行就一行，放不下折两行（不再截成"成为能独…"）。
fn title_lines(theme: &Theme, row: &Row, st: &NodeStyle, k: f32, room: f32) -> usize {
    measure::wrap(theme.shown_title(&row.title).0, st.title.size, st.title.tracking, (room / k).max(1.0), 2).len().max(1)
}

/// 一张卡多大（屏幕像素）：宽 = 字宽 + 两边，不超过 max_w；高 = 一行或两行。with_chip、tick 同 `paint`。
pub fn size(theme: &Theme, row: &Row, st: &NodeStyle, k: f32, max_w: f32, with_chip: bool, tick: bool) -> [f32; 2] {
    let m = metrics(st, k);
    let wide = |s: &str, ts: &kb_theme::TextStyle| measure::width(s, ts.size, ts.tracking) * k;
    let (chip, tail) = meta(row, with_chip);
    let line = chip.map_or(0.0, |g| wide(&g.title, &st.tag) + m.inset * 2.0 + m.gap * 2.0) + tail.as_deref().map_or(0.0, |t| wide(t, &st.minor));
    let w = (text_x(row, &m) + ring_room(theme, k, &m, tick) + wide(theme.shown_title(&row.title).0, &st.title).max(line) + m.pad)
        .max((st.size[0] / 2.0) * k)
        .min(max_w);
    let room = w - text_x(row, &m) - ring_room(theme, k, &m, tick) - m.pad;
    let h = (m.inset * 2.0 + m.title_h * title_lines(theme, row, st, k, room) as f32 + if chip.is_some() || tail.is_some() { m.gap + m.meta_h } else { 0.0 }).max(st.size[1] * k);
    [w, h]
}

/// 卡左边的圈（点它写 done）占的格：卡的左边到字的起点，整张卡高（好点）。
pub fn tick_cell(theme: &Theme, row: &Row, st: &NodeStyle, k: f32, rect: Rect) -> Rect {
    let m = metrics(st, k);
    [rect[0], rect[1], rect[0] + text_x(row, &m) + ring_room(theme, k, &m, true), rect[3]]
}

/// 在 rect 画一张卡（st 已经按这张卡的颜色合好）。with_chip = 第二行画不画所属目标的小签。
/// tick = Some(做完没有)：字前面一个圈，做完的圈涂实、字变浅加划线（待办行的画法，rows::title 同一套）。
pub fn paint(p: &mut Painter, row: &Row, rect: Rect, st: &NodeStyle, with_chip: bool, tick: Option<bool>) {
    let k = p.k;
    let m = metrics(st, k);
    sheet::paint(p, rect, st, st.fill);
    let [x0, y0, x1, y1] = rect;
    if tint(row).is_some() && m.strip > 0.0 {
        let x = x0 + m.inset;
        pill(p, [x, y0 + m.lead_pad, x + m.strip, y1 - m.lead_pad], m.strip / 2.0, st.lead.color);
    }
    let mut tx = x0 + text_x(row, &m);
    let mut ts = st.title;
    if let Some(done) = tick {
        let ring = p.theme.component_style(kb_domain::view::KIND, "ring");
        let side = ring.size[0] * k;
        parts::ring(p, &ring, st.fill, [tx, y0 + m.inset + (m.title_h - side) / 2.0], side, done, 1);
        tx += ring_room(p.theme, k, &m, true);
        if done {
            ts = TextStyle { color: st.tag.color, ..ts };
        }
    }
    let room = (x1 - tx - m.pad).max(0.0);
    let lines = title_lines(p.theme, row, st, k, room);
    p.title(&row.title, &ts, tx, y0 + m.inset, room, Align::Start, lines as f32);
    if tick == Some(true) {
        let w = (measure::width(p.shown(&row.title), ts.size, ts.tracking) * k).min(room);
        let mid = y0 + m.inset + m.title_h / 2.0;
        p.line(&polyline(&[[tx, mid], [tx + w, mid]], false), st.strike.color, st.strike.width * k, [0.0, 0.0], 2);
    }
    let (chip, tail) = meta(row, with_chip);
    if chip.is_none() && tail.is_none() {
        return;
    }
    let y = y0 + m.inset + m.title_h * lines as f32 + m.gap;
    let mut x = tx;
    if let Some(g) = chip {
        let w = (measure::width(&g.title, st.tag.size, st.tag.tracking) * k + m.inset * 2.0).min(room);
        pill(p, [x, y, x + w, y + m.meta_h], st.band * k, st.fill2);
        p.text(&g.title, &st.tag, x + m.inset, y, w - m.inset * 2.0, Align::Start, 1.0);
        x += w + m.gap * 2.0;
    }
    if let Some(d) = tail {
        p.text(&d, &st.minor, x, y + (m.meta_h - st.minor.size * st.minor.line_height * k) / 2.0, (x1 - x - m.pad).max(0.0), Align::Start, 1.0);
    }
}

/// 日历、时间线里一行的卡：区域色细条 + 标题；`sheet` = 垫一块卡面（时间线的条、拖起来的卡），月格里平时不垫。样式是 `[component.view_event]`。
pub fn line(p: &mut Painter, es: &NodeStyle, row: &Row, r: Rect, sheet: bool) {
    let k = p.k;
    if sheet {
        sheet::paint(p, r, es, es.fill);
    }
    let (strip, pad) = (es.lead.width * k, es.padding * k / 2.0);
    pill(p, [r[0] + pad, r[1] + pad, r[0] + pad + strip, r[3] - pad], strip / 2.0, es.lead.color);
    let x = r[0] + pad + strip + pad;
    p.title(&row.title, &es.title, x, (r[1] + r[3] - parts::line_h(&es.title, k)) / 2.0, (r[2] - x - pad).max(0.0), Align::Start, 1.0);
}

/// 一块实心圆角矩形（细条、小签底）：直接出图元，不走路径。
pub fn pill(p: &mut Painter, rect: Rect, radius: f32, color: kb_theme::Rgba) {
    if color.0[3] > 0.0 {
        p.out.push(Prim::Fill { rect, radius, corner: 1.0, color: p.fade(color) });
    }
}

/// 色签的实心色：色板名那一家的 solid（区域色和目标色同一条规则，`Theme::family`）；没有颜色是 None。
pub fn chip_solid(theme: &Theme, chip: &Chip) -> Option<kb_theme::Rgba> {
    theme.family(chip.tint.as_deref()?)?.get("solid")
}

/// 色签的色板名（日程块按它取卡样式）。
pub fn chip_tint(row: &Row) -> Option<&str> {
    row.chip.as_ref()?.tint.as_deref()
}

/// 这张卡该用的样式：目标色 + 拖没拖起来。
pub fn style<'s>(looks: &'s mut Looks, row: &Row, lifted: bool) -> &'s NodeStyle {
    looks.get(tint(row), lifted)
}
