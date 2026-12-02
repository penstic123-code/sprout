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

/// 截图取景，逐个方向定：整块白板在这个方向上放得进窗口（屏幕像素 screen），这个方向就对准总览的中心，
/// 放不进就对准一个中心主题。不按一个固定的缩放分界：分界写死时窗口大小一变，内容就偏到一边、另一边空着。
#[cfg(feature = "shots")] // 只有截图用
pub fn frame(snap: &Snapshot, zoom: f64, dpr: f64, screen: [f64; 2]) -> [f64; 2] {
    let b = bounds(snap.instances.iter());
    let (all, home) = (overview(snap), home(snap));
    let fits = |axis: usize| (b[axis + 2] - b[axis]) * zoom * dpr <= screen[axis];
    [if fits(0) { all[0] } else { home[0] }, if fits(1) { all[1] } else { home[1] }]
}

fn middle<'a>(instances: impl Iterator<Item = &'a Instance>) -> [f64; 2] {
    let b = bounds(instances);
    if b[0] <= b[2] { [(b[0] + b[2]) / 2.0, (b[1] + b[3]) / 2.0] } else { [0.0, 0.0] }
}

/// 实例中心的外接框；没有实例时左边大于右边。
fn bounds<'a>(instances: impl Iterator<Item = &'a Instance>) -> [f64; 4] {
    // 框里的实例 pos 是框的局部坐标，不能和根空间的混着取外接框；框本身（根空间的实例）已在其中。
    instances.filter(|i| i.parent.is_none()).fold([f64::MAX, f64::MAX, f64::MIN, f64::MIN], |b, i| [b[0].min(i.pos[0]), b[1].min(i.pos[1]), b[2].max(i.pos[0]), b[3].max(i.pos[1])])
}
