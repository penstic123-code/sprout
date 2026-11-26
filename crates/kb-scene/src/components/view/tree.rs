//! 目标树画法（design/views.md「目标层级」）：行由出数沿包含关系展开好（`Row::parent`，先根后子），这里只摆和画。
//! 从左往右一层一列（长期 → 中期 → 短期和待办），排布用 kb-layout `tree::run`（同白板的树状图），父在子的中间，
//! 父子之间一道折线。每个节点是一张小卡（card.rs，不画所属目标的小签：线已经说了属于谁），目标卡第二行写进度"3/5"。
//! 列宽 = 一张小卡的最宽，层数多了就平分纸宽；纸底放不下的节点不画，最后写"还有 N 张"。
//! 拖一张卡到另一张卡上 = 挂到它下面：每个节点都报 `Hit::Parent`（在 mod.rs 统一加），kb-app 发 reparent。

use std::collections::HashMap;

use kb_domain::{view::{Row, Show}, Id};
use kb_theme::NodeStyle;

use crate::{
    components::Hit,
    draw::{Align, Rect},
    measure,
    painter::Painter,
    path::polyline,
};

use super::{card, parts, Drawing, Vx};

pub struct Tree;

struct Lay<'a> {
    nodes: Vec<(&'a Row, Rect)>,
    more: usize,
}

fn lay<'a>(vx: &Vx<'a>, cs: &NodeStyle) -> Lay<'a> {
    let (b, k, st) = (vx.body, vx.cx.k, vx.st);
    let rows = &vx.feed.rows;
    // 层数：行是先根后子，父的层一定先算好。
    let mut depth: HashMap<Id, usize> = HashMap::new();
    for r in rows {
        let d = r.parent.and_then(|p| depth.get(&p)).map_or(0, |d| d + 1);
        depth.insert(r.id, d);
    }
    let levels = depth.values().max().map_or(1, |d| d + 1) as f32;
    let (col_gap, row_gap) = (st.band * k, st.padding * k / 2.0);
    let max_w = (cs.size[0] * k).min((b[2] - b[0] - col_gap * (levels - 1.0)) / levels);
    if max_w <= 0.0 {
        return Lay { nodes: Vec::new(), more: rows.len() };
    }
    let sizes: Vec<[f32; 2]> = rows.iter().map(|r| card::size(r, cs, k, max_w, false)).collect();
    let input: Vec<kb_layout::tree::Node> = rows.iter().zip(&sizes).map(|(r, s)| kb_layout::tree::Node { id: r.id, parent: r.parent, size: [s[0] as f64, s[1] as f64] }).collect();
    let at = kb_layout::tree::run(&input, [col_gap as f64, row_gap as f64]);
    let pitch = parts::pitch(st, k);
    let mut nodes = Vec::new();
    for ((row, [w, h]), (_, [cx, cy])) in rows.iter().zip(&sizes).zip(at) {
        // 一列里的卡左边对齐（宽看内容，居中会参差）：列的左边 = 中心 − 列宽一半。
        let x = b[0] + cx as f32 - max_w / 2.0;
        let y = b[1] + cy as f32 - h / 2.0;
        if y + h <= b[3] - pitch {
            nodes.push((row, [x, y, x + w, y + h]));
        }
    }
    let more = rows.len() - nodes.len();
    Lay { nodes, more }
}

impl Drawing for Tree {
    fn show(&self) -> Show {
        Show::Tree
    }

    fn build(&self, vx: &Vx, p: &mut Painter) {
        let (st, k) = (vx.st, p.k);
        let mut looks = card::Looks::new(vx.cx.theme);
        let l = lay(vx, looks.get(None, false));
        let lift = vx.cx.lift.map(|(id, _)| id);
        // 父子之间的折线：父的右边中点 → 两列中间 → 子的左边中点。拖起来的那张不连。
        let at: HashMap<Id, Rect> = l.nodes.iter().map(|(r, rc)| (r.id, *rc)).collect();
        let (ink, w) = (st.rule.color, st.rule.width * k);
        for (i, (row, rc)) in l.nodes.iter().enumerate() {
            if let Some(pr) = row.parent.and_then(|p| at.get(&p)).filter(|_| lift != Some(row.id)) {
                let (y0, y1) = ((pr[1] + pr[3]) / 2.0, (rc[1] + rc[3]) / 2.0);
                let mx = rc[0] - st.band * k / 2.0;
                p.line(&polyline(&[[pr[2], y0], [mx, y0], [mx, y1], [rc[0], y1]], false), ink, w, [0.0, 0.0], i as u32 + 1);
            }
        }
        let (dim, base) = (parts::dim(vx.cx.theme), p.opacity);
        let mut lifted = None;
        for &(row, rc) in &l.nodes {
            if lift == Some(row.id) {
                lifted = Some((row, rc));
                continue;
            }
            p.opacity = if vx.feed.lit(row) { base } else { base * dim };
            card::paint(p, row, rc, card::style(&mut looks, row, false), false);
        }
        p.opacity = base;
        if let (Some((row, rc)), Some((_, [dx, dy]))) = (lifted, vx.cx.lift) {
            card::paint(p, row, [rc[0] + dx, rc[1] + dy, rc[2] + dx, rc[3] + dy], card::style(&mut looks, row, true), false);
        }
        if l.more > 0 {
            let s = parts::more(l.more);
            let b = vx.body;
            let pitch = parts::pitch(st, k);
            p.text(&s, &st.tag, b[0], parts::text_top(&st.tag, k, b[3] - pitch, pitch), measure::width(&s, st.tag.size, st.tag.tracking) * k + 1.0, Align::Start, 1.0);
        }
    }

    fn hits(&self, vx: &Vx) -> Vec<(Rect, Hit)> {
        let mut looks = card::Looks::new(vx.cx.theme);
        lay(vx, looks.get(None, false)).nodes.into_iter().map(|(r, rc)| (rc, Hit::Card(r.id))).collect()
    }
}
