//! 视口一开始对准哪里：规则，不画东西。

use kb_domain::{Instance, Snapshot};

/// 所有实例的外接框中心（总览时对准这里）。
pub fn overview(snap: &Snapshot) -> [f64; 2] {
    middle(snap.instances.iter())
}

/// 第一个中心主题所在区域的中心；没有中心主题就看总览。
pub fn home(snap: &Snapshot) -> [f64; 2] {
    let topic = snap.instances.iter().find(|i| snap.nodes.get(&i.node).is_some_and(|n| n.kind == "topic"));
    topic.map_or_else(|| overview(snap), |t| middle(snap.instances.iter().filter(|i| i.region == t.region)))
}

fn middle<'a>(instances: impl Iterator<Item = &'a Instance>) -> [f64; 2] {
    let mut any = false;
    let b = instances.fold([f64::MAX, f64::MAX, f64::MIN, f64::MIN], |b, i| {
        any = true;
        [b[0].min(i.pos[0]), b[1].min(i.pos[1]), b[2].max(i.pos[0]), b[3].max(i.pos[1])]
    });
    if any { [(b[0] + b[2]) / 2.0, (b[1] + b[3]) / 2.0] } else { [0.0, 0.0] }
}
