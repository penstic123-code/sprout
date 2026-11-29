//! 在一块白板上找空位：kb-layout `free_spot` 加上"哪些算占着"。收集盒照建议放过去的落点、AI 往用户白板上摆这一步的卡
//! （design/ai-demo.md「目标白板」：永远不压用户的东西）共用这一处。
//! 占着的 = 这块板上直接摆着的全部实例（框按 kb-layout 现算的真大小）；根空间里看不见的演示板不算。

use kb_domain::{Id, Snapshot};
use kb_layout::{
    place::{free_spot, Rect},
    space::Spaces,
};

use crate::settings::SpaceSettings;

/// 区域 region 里、框 parent（None = 根空间）这一层上，离 near 最近的一块 size 大的空位（中心，这一层的坐标）。
/// near 为 None 就取这一层已有东西的中心（空的就是原点）。
pub fn free_in(snap: &Snapshot, s: &SpaceSettings, region: Id, parent: Option<Id>, near: Option<[f64; 2]>, size: [f64; 2]) -> [f64; 2] {
    let spaces = Spaces::of(snap, s.geometry());
    let taken: Vec<Rect> = snap.instances.iter().filter(|i| i.region == region && i.parent == parent && (parent.is_some() || region == kb_domain::shelf::ID || kb_domain::board::on_map(snap, i))).map(|i| Rect { c: i.pos, s: spaces.size(i.id) }).collect();
    let centre = || if taken.is_empty() { [0.0; 2] } else { [0, 1].map(|a| taken.iter().map(|r| r.c[a]).sum::<f64>() / taken.len() as f64) };
    free_spot(near.unwrap_or_else(centre), size, &taken, s.pad)
}
