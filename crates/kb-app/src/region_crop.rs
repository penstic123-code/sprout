//! 只画一块区域时的快照裁剪：浮窗读书白板、聊天预览共用这一份（一处实现）。
//! 为什么：把整张快照交给白板缓存重建，代价和整库大小成正比；裁到区域内再画，只和这块区域有关。
//! 指纹为什么：聊天预览以前按整库 rev 缓存，库里任何地方一改全部预览重画；
//! 现在按裁出来的内容算指纹，区域内容没变就沿用画好的图元。

use std::{
    collections::HashSet,
    hash::{Hash, Hasher},
};

use kb_domain::{Id, Snapshot};

/// 区域内的实例、组件、笔迹，加它们引用的笔记和两端都在其中的线；区域表整张留着（很小）。
pub fn crop(snap: &Snapshot, region: Id) -> Snapshot {
    let instances: Vec<_> = snap.instances.iter().filter(|i| i.region == region).cloned().collect();
    let nodes: HashSet<Id> = instances.iter().map(|i| i.node).collect();
    Snapshot {
        rev: snap.rev,
        nodes: nodes.iter().filter_map(|id| snap.nodes.get(id).map(|n| (*id, n.clone()))).collect(),
        instances,
        regions: snap.regions.clone(),
        relations: snap.relations.iter().filter(|r| nodes.contains(&r.from) && nodes.contains(&r.to)).cloned().collect(),
        components: snap.components.iter().filter(|(_, c)| c.region == region).map(|(k, c)| (*k, c.clone())).collect(),
        strokes: snap.strokes.iter().filter(|(_, s)| s.region == region).map(|(k, s)| (*k, s.clone())).collect(),
        props: nodes.iter().filter_map(|id| snap.props.get(id).map(|p| (*id, p.clone()))).collect(),
        updated: nodes.iter().filter_map(|id| snap.updated.get(id).map(|u| (*id, *u))).collect(),
        bends: snap.bends.clone(),
    }
}

/// 裁出来的内容的指纹：内容一样就一样，和整库 rev 无关。笔记按 id 排好再算（HashMap 顺序不定）。
pub fn fingerprint(sub: &Snapshot) -> u64 {
    let mut h = std::collections::hash_map::DefaultHasher::new();
    let mut nodes: Vec<_> = sub.nodes.values().collect();
    nodes.sort_by_key(|n| n.id);
    let parts = (&sub.instances, nodes, &sub.relations, sub.components.values().collect::<Vec<_>>(), sub.strokes.values().collect::<Vec<_>>());
    serde_json::to_vec(&parts).unwrap_or_default().hash(&mut h);
    h.finish()
}
