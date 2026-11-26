//! 历史回放的纯规则：从当前快照出发，沿操作日志倒着应用逆向改动，得到旧版本的快照；
//! 再从中取出一块白板（区域）要画的内容。读日志在 kb-store，缓存在 kb-command，这里只有规则。

use serde::Serialize;

use crate::{Change, Component, Id, Instance, Node, OpRecord, Region, Relation, Snapshot, Stroke};

/// 倒回到 `rev`：`snap` 是比 `rev` 新的快照，`ops` 是版本号大于 `rev`、不大于 `snap.rev` 的操作，从旧到新。
/// 整张快照一起倒（而不是只倒区域相关的对象）：双链关系按标题解析，要看全部节点才倒得对。
pub fn rewind(snap: &Snapshot, ops: &[OpRecord], rev: u64) -> Snapshot {
    let mut s = snap.clone();
    for rec in ops.iter().rev() {
        for ch in rec.op.changes.iter().rev() {
            // 倒回去后这张卡上一次是哪个版本改的，要翻更早的日志才知道：不猜，当没有记录。
            if let Change::Note { before, after } = ch {
                before.iter().chain(after).for_each(|n| {
                    s.updated.remove(&n.node.id);
                });
            }
            s.apply(&ch.inverse());
        }
    }
    s.rev = rev;
    s
}

/// 一块白板在某个版本的样子：区域、区域里的实例、这些实例的节点（标题和正文）、节点之间的关系，以及区域里的组件和笔迹。
#[derive(Clone, PartialEq, Debug, Serialize)]
pub struct RegionView {
    pub region: Region,
    pub instances: Vec<Instance>,
    pub nodes: Vec<Node>,
    pub relations: Vec<Relation>,
    pub components: Vec<Component>,
    pub strokes: Vec<Stroke>,
}

pub fn region_view(snap: &Snapshot, region: Id) -> Option<RegionView> {
    let region = snap.regions.get(&region)?.clone();
    let instances: Vec<Instance> = snap.instances.iter().filter(|i| i.region == region.id).cloned().collect();
    let mut ids: Vec<Id> = instances.iter().map(|i| i.node).collect();
    ids.sort();
    ids.dedup();
    let nodes = ids.iter().filter_map(|id| snap.nodes.get(id).cloned()).collect();
    let relations = snap.relations.iter().filter(|r| ids.binary_search(&r.from).is_ok() && ids.binary_search(&r.to).is_ok()).cloned().collect();
    let components = snap.components.values().filter(|c| c.region == region.id).cloned().collect();
    let strokes = snap.strokes.values().filter(|s| s.region == region.id).cloned().collect();
    Some(RegionView { region, instances, nodes, relations, components, strokes })
}
