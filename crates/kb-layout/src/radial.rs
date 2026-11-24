//! 放射：聚焦用。钉住的节点是中心，不动；和中心直接相连的排第一圈，再隔一层的排第二圈，
//! 跟在把它们连进来的那个第一圈节点后面。第一圈按 lane（关系类型）分扇区，强的（weight 大）离中心近。

use std::collections::{BTreeMap, HashMap, HashSet};
use std::f64::consts::TAU;

use kb_domain::Id;

use crate::{Input, Layout};

pub struct Radial;

impl Layout for Radial {
    fn name(&self) -> &str {
        "radial"
    }

    fn run(&self, input: &Input) -> Vec<(Id, [f64; 2])> {
        let Some(center) = input.nodes.iter().find(|n| n.pinned) else { return Vec::new() };
        let (k, c) = (input.spacing, center.pos);
        let movable: HashSet<Id> = input.nodes.iter().filter(|n| !n.pinned).map(|n| n.id).collect();
        // 第一圈：和中心相连的（同一个节点只取最强的那条边）。
        let mut first: HashMap<Id, (u32, f64)> = HashMap::new();
        for e in &input.edges {
            let other = if e.a == center.id { e.b } else if e.b == center.id { e.a } else { continue };
            if movable.contains(&other) {
                let s = first.entry(other).or_insert((e.lane, e.weight));
                if e.weight > s.1 {
                    *s = (e.lane, e.weight);
                }
            }
        }
        // 按 lane 分组，组内强的在前；顺序确定，同样的输入同样的摆法。
        let mut lanes: BTreeMap<u32, Vec<(Id, f64)>> = BTreeMap::new();
        for (id, (lane, w)) in &first {
            lanes.entry(*lane).or_default().push((*id, *w));
        }
        for v in lanes.values_mut() {
            v.sort_by(|a, b| b.1.total_cmp(&a.1).then(a.0.cmp(&b.0)));
        }
        let count = first.len().max(1) as f64;
        let (lo, hi) = first.values().fold((f64::MAX, f64::MIN), |(lo, hi), (_, w)| (lo.min(*w), hi.max(*w)));
        // 圈要够大，放得下这么多张卡。
        let base = (k * 1.4).max(count * k * 0.8 / TAU);
        let mut out = Vec::new();
        let mut polar: HashMap<Id, (f64, f64)> = HashMap::new();
        let mut a0 = -TAU / 4.0;
        for v in lanes.values() {
            let share = TAU * v.len() as f64 / count;
            for (i, (id, w)) in v.iter().enumerate() {
                let a = a0 + share * (i as f64 + 0.5) / v.len() as f64;
                let strong = if hi > lo { (w - lo) / (hi - lo) } else { 1.0 };
                let r = base * (1.3 - 0.3 * strong);
                out.push((*id, [c[0] + r * a.cos(), c[1] + r * a.sin()]));
                polar.insert(*id, (a, r));
            }
            a0 += share;
        }
        // 第二圈：每个节点跟在第一个把它连进来的第一圈节点后面，兄弟们在那一格角度里散开、内外错开。
        let mut second: BTreeMap<Id, Vec<Id>> = BTreeMap::new();
        let mut placed: HashSet<Id> = first.keys().copied().collect();
        placed.insert(center.id);
        for e in &input.edges {
            for (p, q) in [(e.a, e.b), (e.b, e.a)] {
                if polar.contains_key(&p) && movable.contains(&q) && placed.insert(q) {
                    second.entry(p).or_default().push(q);
                }
            }
        }
        let slot = TAU / count;
        for (parent, kids) in second {
            let (a, r) = polar[&parent];
            for (i, id) in kids.iter().enumerate() {
                let t = a + slot * ((i as f64 + 0.5) / kids.len() as f64 - 0.5);
                let rr = r + k * (1.0 + 0.35 * (i % 2) as f64);
                out.push((*id, [c[0] + rr * t.cos(), c[1] + rr * t.sin()]));
            }
        }
        out
    }
}
