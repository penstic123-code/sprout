//! 四象限画法（design/views.md、ui-redesign.md「日程规矩」坐标面）：一张微微凸起的大纸（同区域），两根轴在中间相交——横轴紧急（左不急 → 右急），
//! 竖轴重要（下不重要 → 上重要）。位置就是优先级：卡的中心 = 内区 + (u, 1 − v) × 内区大小，u = urgency、v = importance（0–1）；
//! 象限由位置决定，不另存。象限名淡淡坐在外角，带张数。
//!
//! 内区是纸里四边各让出半张最宽的卡（上下再让出象限名那一条），所以 u、v 取 0 或 1 的卡也不出纸；
//! 松手处换回 u、v 用同一个内区（`Hit::Plane`），拖到哪写到哪，不吸附。
//! 重要的先放，撞上已放好的卡就竖着让开（中心在下就挪到它下面），让几次还撞就不画，底下写"还有 N 张"；
//! 每帧同一份输入同一个结果。张数按全部的行算。
//! 规划页的点亮筛选、目标色签都来自 feed（`Feed::focus`、`Row::goal`），这里只照着画。

use kb_domain::{prop::Value, view::{Row, Show}};
use kb_theme::NodeStyle;

use crate::{
    components::Hit,
    draw::{Align, Rect},
    measure,
    painter::Painter,
    path::polyline,
};

use super::{card, parts, Drawing, Vx};

pub struct Matrix;

/// 象限名：右上、左上、右下、左下（同 `quad` 的下标）。
const QUADS: [&str; 4] = ["马上做", "排时间", "顺手做", "放一放"];
/// 轴两头的字：左、右、上、下。
const AXES: [&str; 4] = ["不急", "急", "重要", "不重要"];
/// 一张卡最多让几次（让开一张又撞上另一张再让），还撞就不画。
const SETTLE_ROUNDS: usize = 6;

struct Placed<'a> {
    row: &'a Row,
    rect: Rect,
}

struct Lay<'a> {
    /// 卡中心能落的范围（松手处也按它换回 u、v）。
    inner: Rect,
    cards: Vec<Placed<'a>>,
    more: usize,
    counts: [usize; 4],
}

/// 0–1 的那个属性；没写的放在正中（两根轴的交点），一眼看得出还没排。
fn axis(row: &Row, name: &str) -> f32 {
    match row.props.iter().find(|(k, _)| k == name) {
        Some((_, Value::Number(s))) => s.parse::<f32>().map_or(0.5, |x| x.clamp(0.0, 1.0)),
        _ => 0.5,
    }
}

fn uv(row: &Row) -> [f32; 2] {
    [axis(row, "urgency"), axis(row, "importance")]
}

fn quad([u, v]: [f32; 2]) -> usize {
    match (u >= 0.5, v >= 0.5) {
        (true, true) => 0,
        (false, true) => 1,
        (true, false) => 2,
        (false, false) => 3,
    }
}

fn overlap(a: Rect, b: Rect, gap: f32) -> bool {
    a[0] < b[2] + gap && b[0] < a[2] + gap && a[1] < b[3] + gap && b[1] < a[3] + gap
}

fn lay<'a>(vx: &Vx<'a>, cs: &NodeStyle) -> Lay<'a> {
    let (b, k, st) = (vx.body, vx.cx.k, vx.st);
    let rows = &vx.feed.rows;
    // 先算好每行的 u、v（排序、张数、摆放都用，不在比较里反复认数）。
    let keyed: Vec<(&Row, [f32; 2])> = rows.iter().map(|r| (r, uv(r))).collect();
    let mut counts = [0; 4];
    for (_, p) in &keyed {
        counts[quad(*p)] += 1;
    }
    let band = st.band * k;
    let max_w = cs.size[0] * k;
    // 两行的卡多高（量一张带目标和时间的样子），内区上下各让出半张。
    let tall = cs.padding * k * 4.0 / 3.0 + (cs.title.size * cs.title.line_height + cs.tag.size * cs.tag.line_height) * k + cs.padding * k / 3.0;
    let inner = [b[0] + max_w / 2.0, b[1] + band + tall / 2.0, b[2] - max_w / 2.0, b[3] - band - tall / 2.0];
    let (iw, ih) = (inner[2] - inner[0], inner[3] - inner[1]);
    if iw <= 0.0 || ih <= 0.0 {
        return Lay { inner, cards: Vec::new(), more: rows.len(), counts };
    }
    let mut order: Vec<&(&Row, [f32; 2])> = keyed.iter().collect();
    order.sort_by(|a, b| b.1[1].total_cmp(&a.1[1]));
    // 最多试几张看面积：纸里铺得下几张最大的卡（只是给每帧的活封个顶，真正放不放得下看下面的避让）。
    let room = (((b[2] - b[0]) * (b[3] - b[1] - band * 2.0)) / (max_w * tall)).floor().max(0.0) as usize;
    order.truncate(room);
    let gap = cs.padding * k * 2.0 / 3.0;
    // 重要的先放；撞上已放好的就竖着让开（中心在下就挪到它下面，否则上面），让几次还撞、或让出了内区就不画。
    let mut cards: Vec<Placed> = Vec::new();
    for &&(row, [u, v]) in &order {
        let [w, h] = card::size(row, cs, k, max_w, true);
        let c = [inner[0] + u * iw, inner[1] + (1.0 - v) * ih];
        let mut r = [c[0] - w / 2.0, c[1] - h / 2.0, c[0] + w / 2.0, c[1] + h / 2.0];
        let mut free = false;
        for _ in 0..SETTLE_ROUNDS {
            let Some(o) = cards.iter().map(|p| p.rect).find(|o| overlap(r, *o, gap)) else {
                free = true;
                break;
            };
            let top = if r[1] + r[3] >= o[1] + o[3] { o[3] + gap } else { o[1] - gap - h };
            if top + h / 2.0 < inner[1] || top + h / 2.0 > inner[3] {
                break;
            }
            r[1] = top;
            r[3] = top + h;
        }
        if free {
            cards.push(Placed { row, rect: r });
        }
    }
    let more = rows.len() - cards.len();
    Lay { inner, cards, more, counts }
}

/// 一行字的高。
fn line_h(ts: &kb_theme::TextStyle, k: f32) -> f32 {
    ts.size * ts.line_height * k
}

fn width(s: &str, ts: &kb_theme::TextStyle, k: f32) -> f32 {
    measure::width(s, ts.size, ts.tracking) * k
}

impl Drawing for Matrix {
    fn show(&self) -> Show {
        Show::Matrix
    }

    fn build(&self, vx: &Vx, p: &mut Painter) {
        let (st, k, b) = (vx.st, p.k, vx.body);
        let mut looks = card::Looks::new(vx.cx.theme);
        let l = lay(vx, looks.get(None, false));
        let (mx, my) = ((b[0] + b[2]) / 2.0, (b[1] + b[3]) / 2.0);
        // 两根轴，右头、上头各一个小箭头。
        let (ink, w) = (st.rule.color, st.rule.width * k);
        let a = st.tag.size * k / 2.0;
        p.line(&polyline(&[[b[0], my], [b[2], my]], false), ink, w, [0.0, 0.0], 1);
        p.line(&polyline(&[[mx, b[3]], [mx, b[1]]], false), ink, w, [0.0, 0.0], 2);
        p.line(&polyline(&[[b[2] - a, my - a], [b[2], my], [b[2] - a, my + a]], false), ink, w, [0.0, 0.0], 3);
        p.line(&polyline(&[[mx - a, b[1] + a], [mx, b[1]], [mx + a, b[1] + a]], false), ink, w, [0.0, 0.0], 4);
        let (tag, th) = (&st.tag, line_h(&st.tag, k));
        let gap = st.padding * k / 2.0;
        p.text(AXES[0], tag, b[0], my + gap / 2.0, b[2] - b[0], Align::Start, 1.0);
        p.text(AXES[1], tag, b[2] - width(AXES[1], tag, k), my + gap / 2.0, b[2] - b[0], Align::Start, 1.0);
        p.text(AXES[2], tag, mx + gap, b[1], b[2] - mx, Align::Start, 1.0);
        p.text(AXES[3], tag, mx + gap, b[3] - th, b[2] - mx, Align::Start, 1.0);
        // 象限名坐在外角（右上、左上、右下、左下），后面跟张数。
        let name = &st.minor;
        let nh = line_h(name, k);
        for (q, label) in QUADS.iter().enumerate() {
            let count = l.counts[q].to_string();
            let (nw, cw) = (width(label, name, k), width(&count, tag, k));
            let right = q % 2 == 0;
            let x = if right { b[2] - nw - gap - cw } else { b[0] };
            let y = if q < 2 { b[1] } else { b[3] - nh };
            p.text(label, name, x, y, nw + 1.0, Align::Start, 1.0);
            p.text(&count, tag, x + nw + gap, y + nh - th, cw + 1.0, Align::Start, 1.0);
        }
        let dim = parts::dim(vx.cx.theme);
        let base = p.opacity;
        let lifted = vx.cx.lift.and_then(|(id, d)| l.cards.iter().find(|c| c.row.id == id).map(|c| (c, d)));
        for c in l.cards.iter().filter(|c| lifted.is_none_or(|(x, _)| x.row.id != c.row.id)) {
            p.opacity = if vx.feed.lit(c.row) { base } else { base * dim };
            card::paint(p, c.row, c.rect, card::style(&mut looks, c.row, false), true);
        }
        p.opacity = base;
        if let Some((c, [dx, dy])) = lifted {
            card::paint(p, c.row, [c.rect[0] + dx, c.rect[1] + dy, c.rect[2] + dx, c.rect[3] + dy], card::style(&mut looks, c.row, true), true);
        }
        if l.more > 0 {
            let s = parts::more(l.more);
            p.text(&s, tag, mx - width(&s, tag, k) - gap, b[3] - th, b[2] - b[0], Align::Start, 1.0);
        }
    }

    fn hits(&self, vx: &Vx) -> Vec<(Rect, Hit)> {
        let mut looks = card::Looks::new(vx.cx.theme);
        let l = lay(vx, looks.get(None, false));
        let keys = [vx.feed.field("urgency").to_string(), vx.feed.field("importance").to_string()];
        let mut out = vec![(vx.body, Hit::Plane(vx.feed.drop.clone(), keys, l.inner))];
        out.extend(l.cards.iter().map(|c| (c.rect, Hit::Card(c.row.id))));
        out
    }
}
