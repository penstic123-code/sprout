//! "一块白板"认哪几种 id（design/ai-demo.md「目标白板」）：根空间里的区域（白板）、框实例（子白板）、
//! 演示板的枢纽卡（经它的框实例）。聊天的目标白板、步骤块的 `board`、可搜索的白板列表都按这里认，不各写一套。

use crate::{demo, Id, Instance, Node, Snapshot};

/// 用户新建子白板（空框）的枢纽卡 kind；空着时 kb-layout 也把它当框画出来，可拖卡进去、可双击飞过去。
pub const KIND: &str = "group";

/// 实例在不在主地图上（design/map.md R1），只在这里判断：建根空间、找空位、数卡都调它。
/// 看它和每一层父级：在页面上、在架子上（shelf.rs）、是没保留的演示板（demo.rs），子树里的都不算。
pub fn on_map(snap: &Snapshot, inst: &Instance) -> bool {
    std::iter::successors(Some(inst), |i| i.parent.and_then(|p| snap.instance(p))).all(|i| {
        !crate::shelf::holds(i)
            && snap.regions.get(&i.region).is_none_or(|r| r.page.is_none())
            && !snap.nodes.get(&i.node).is_some_and(crate::demo::is_demo)
    })
}

/// 这张卡摆在白板上的实例（不含架子上的，shelf.rs）：找"它在哪块白板"都调它，不要自己 `instances.iter().find(|i| i.node == ..)`——
/// 收回收集盒的卡留着一个架子实例（记着它的样式，摆回来原样），那个实例不在任何白板上。
pub fn placed(snap: &Snapshot, node: Id) -> impl Iterator<Item = &Instance> + '_ {
    snap.instances.iter().filter(move |i| i.node == node && !crate::shelf::holds(i))
}

/// 这个实例是框：下面挂着子实例，或笔记本身是白板（`is_board`）。
pub fn is_frame(snap: &Snapshot, inst: &Instance) -> bool {
    snap.instances.iter().any(|c| c.parent == Some(inst.id)) || snap.nodes.get(&inst.node).is_some_and(is_board)
}

/// 收回收集盒的单张卡留下的架子实例（根上、不是框）：卡的样式和大小存在它上面，摆回白板时原样用（命令 place `put`）。
/// 架子上的框和框里的东西不算：它们按白板整块收回（命令 unplace）。
pub fn shelved_card(snap: &Snapshot, node: Id) -> Option<&Instance> {
    snap.instances.iter().find(|i| i.node == node && is_shelved_card(snap, i))
}

/// `shelved_card` 的判断：这个实例是不是收回的单张卡留下的架子实例。
pub fn is_shelved_card(snap: &Snapshot, i: &Instance) -> bool {
    crate::shelf::holds(i) && i.parent.is_none() && !is_frame(snap, i)
}

/// 这张枢纽卡即使还没有子卡也是一块白板（新建的空子白板，或 AI 演示板）。
pub fn is_board(node: &Node) -> bool {
    node.kind == KIND || demo::is_demo(node)
}

/// 一块白板落在哪个空间：区域的根空间，或某个框实例里面。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Space {
    Root(Id),
    Frame { region: Id, frame: Id },
}

impl Space {
    pub fn region(self) -> Id {
        match self {
            Space::Root(r) | Space::Frame { region: r, .. } => r,
        }
    }

    pub fn parent(self) -> Option<Id> {
        match self {
            Space::Root(_) => None,
            Space::Frame { frame, .. } => Some(frame),
        }
    }
}

/// id 是哪块白板：区域、框实例、演示板枢纽卡都认；返回（空间，名字）。页面（自建页）不是白板，认不出就是 None。
pub fn space(snap: &Snapshot, id: Id) -> Option<(Space, String)> {
    if let Some(r) = snap.regions.get(&id) {
        return (r.page.is_none() && r.id != crate::shelf::ID).then(|| (Space::Root(r.id), r.name.clone()));
    }
    let inst = snap.instance(id).map(|i| i.id).or_else(|| demo::frame(snap, id))?;
    let i = snap.instance(inst)?;
    let name = snap.nodes.get(&i.node).map(|n| n.title.clone()).unwrap_or_default();
    Some((Space::Frame { region: i.region, frame: i.id }, name))
}

/// 全部白板和子白板（可搜索的目标列表）：先各个区域（按名字），再各个框（里面装着东西的实例，含演示板的框；按名字）。
pub fn all(snap: &Snapshot) -> Vec<(Id, String)> {
    let mut regions: Vec<(Id, String)> = snap.regions.values().filter(|r| r.page.is_none() && r.id != crate::shelf::ID).map(|r| (r.id, r.name.clone())).collect();
    regions.sort_by(|a, b| a.1.cmp(&b.1));
    let parents: std::collections::HashSet<Id> = snap.instances.iter().filter_map(|i| i.parent).collect();
    let mut frames: Vec<(Id, String)> = snap
        .instances
        .iter()
        .filter(|i| parents.contains(&i.id) || snap.nodes.get(&i.node).is_some_and(is_board))
        .filter_map(|i| Some((i.id, snap.nodes.get(&i.node)?.title.clone())))
        .collect();
    frames.sort_by(|a, b| a.1.cmp(&b.1));
    regions.extend(frames);
    regions
}
