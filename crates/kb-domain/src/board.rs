//! "一块白板"认哪几种 id（design/ai-demo.md「目标白板」）：根空间里的区域（白板）、框实例（子白板）、
//! 演示板的枢纽卡（经它的框实例）。聊天的目标白板、步骤块的 `board`、可搜索的白板列表都按这里认，不各写一套。

use crate::{demo, Id, Instance, Node, Snapshot};

/// 用户新建子白板（空框）的枢纽卡 kind；空着时 kb-layout 也把它当框画出来，可拖卡进去、可双击飞过去。
pub const KIND: &str = "group";

/// 独立地图的枢纽卡 kind（design/map.md 第 9 节）：放在架子根上，列在地图下拉里，不列在收集盒。
pub const MAP: &str = "map";

/// 一张地图持久化的镜头与排序状态（SQLite `map_state` 表，不进操作日志与撤销）。
/// `map` 为 `"main"`（主地图）或独立地图的框实例 id 字符串；`x, y` 是世界坐标中心。
#[derive(Clone, Debug, PartialEq)]
pub struct MapView {
    pub map: String,
    pub x: f64,
    pub y: f64,
    pub zoom: f64,
    pub at: i64,
    pub ord: i64,
}

/// 实例在哪张地图上（design/map.md 第 9 节）：沿父级找根实例，根在架子上且枢纽卡是 `map` → 返回 `Some(root.id)`；
/// 否则返回 `None`（主地图，或不在独立地图上）。
pub fn map_of(snap: &Snapshot, inst: &Instance) -> Option<Id> {
    let root = std::iter::successors(Some(inst), |i| i.parent.and_then(|p| snap.instance(p))).last()?;
    (crate::shelf::holds(root) && snap.nodes.get(&root.node).is_some_and(|n| n.kind == MAP)).then_some(root.id)
}

/// 这个实例是独立地图的根框（架子上、枢纽卡是 `map`）：地图本身不当普通卡、也不当"区域"列在白板树里。
pub fn is_map(snap: &Snapshot, inst: &Instance) -> bool {
    map_of(snap, inst) == Some(inst.id)
}

/// 一本书的读书白板框（design/map.md 第 9 节）：架子根上 `kind == group`、装着这本书 `excerpt_of` 摘录的框；
/// 还没有摘录时回退按书名匹配架子根 `group` 框。
pub fn book_frame(snap: &Snapshot, book: Id) -> Option<Id> {
    let is_shelf_group = |i: &&Instance| {
        crate::shelf::holds(i)
            && i.parent.is_none()
            && snap.nodes.get(&i.node).is_some_and(|n| n.kind == KIND)
    };
    let excerpt_nodes: std::collections::HashSet<Id> = snap
        .relations
        .iter()
        .filter(|r| r.live() && r.to == book && r.kind == crate::RelationKind::Semantic(crate::excerpt::RELATION.into()))
        .map(|r| r.from)
        .collect();
    if !excerpt_nodes.is_empty()
        && let Some(f) = snap.instances.iter().filter(is_shelf_group).find(|f| {
            snap.instances.iter().any(|c| {
                excerpt_nodes.contains(&c.node)
                    && std::iter::successors(Some(c), |x| x.parent.and_then(|p| snap.instance(p))).any(|x| x.id == f.id)
            })
        })
    {
        return Some(f.id);
    }
    let title = snap.nodes.get(&book).map(|n| n.title.as_str()).filter(|t| !t.is_empty())?;
    snap.instances
        .iter()
        .filter(is_shelf_group)
        .find(|f| snap.nodes.get(&f.node).is_some_and(|n| n.title == title))
        .map(|f| f.id)
}

/// 实例在不在主地图上（design/map.md R1），只在这里判断：建根空间、找空位、数卡都调它。
/// 看它和每一层父级：在页面上、在架子上（shelf.rs）、是没保留的演示板（demo.rs），子树里的都不算。
pub fn on_map(snap: &Snapshot, inst: &Instance) -> bool {
    std::iter::successors(Some(inst), |i| i.parent.and_then(|p| snap.instance(p))).all(|i| {
        !crate::shelf::holds(i)
            && snap.regions.get(&i.region).is_none_or(|r| r.page.is_none())
            && !snap.nodes.get(&i.node).is_some_and(crate::demo::is_demo)
    })
}

/// 这张卡摆在白板上的实例（不含收集盒架子上的单卡与单张，但包含独立地图里的实例，shelf.rs / design/map.md 第 9 节）：
/// 找"它在哪块白板"都调它，不要自己 `instances.iter().find(|i| i.node == ..)`——
/// 收回收集盒的卡留着一个架子实例（记着它的样式，摆回来原样），那个实例不在任何白板上。
pub fn placed(snap: &Snapshot, node: Id) -> impl Iterator<Item = &Instance> + '_ {
    snap.instances.iter().filter(move |i| i.node == node && (!crate::shelf::holds(i) || map_of(snap, i).is_some()))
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

/// 这张枢纽卡即使还没有子卡也是一块白板（新建的空子白板、独立地图，或 AI 演示板）。
pub fn is_board(node: &Node) -> bool {
    node.kind == KIND || node.kind == MAP || demo::is_demo(node)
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

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Region, Status};

    #[test]
    fn map_of_distinguishes_main_shelf_group_and_independent_map() {
        let mut snap = Snapshot::default();
        let main_r = Region { id: Id(1), name: "main".into(), bounds: [0.0; 4], style: None, page: None };
        snap.regions.insert(main_r.id, main_r);
        snap.regions.insert(crate::shelf::ID, crate::shelf::region());

        // 主地图上的区域和卡片
        snap.nodes.insert(Id(10), Node { id: Id(10), kind: KIND.into(), status: Status::Confirmed, title: "主区".into(), body: String::new(), aliases: vec![] });
        snap.nodes.insert(Id(11), Node { id: Id(11), kind: "note".into(), status: Status::Confirmed, title: "主卡".into(), body: String::new(), aliases: vec![] });
        let main_frame = Instance { id: Id(100), node: Id(10), region: Id(1), parent: None, pos: [0.0; 2], size: None, style: None, pad: None, z: None };
        let main_card = Instance { id: Id(101), node: Id(11), region: Id(1), parent: Some(Id(100)), pos: [0.0; 2], size: None, style: None, pad: None, z: None };

        // 架子上的独立地图及其嵌套区域、卡片
        snap.nodes.insert(Id(20), Node { id: Id(20), kind: MAP.into(), status: Status::Confirmed, title: "工作".into(), body: String::new(), aliases: vec![] });
        snap.nodes.insert(Id(21), Node { id: Id(21), kind: KIND.into(), status: Status::Confirmed, title: "子区".into(), body: String::new(), aliases: vec![] });
        snap.nodes.insert(Id(22), Node { id: Id(22), kind: "note".into(), status: Status::Confirmed, title: "图卡".into(), body: String::new(), aliases: vec![] });
        let map_frame = Instance { id: Id(200), node: Id(20), region: crate::shelf::ID, parent: None, pos: [0.0; 2], size: None, style: None, pad: None, z: None };
        let map_sub = Instance { id: Id(201), node: Id(21), region: crate::shelf::ID, parent: Some(Id(200)), pos: [0.0; 2], size: None, style: None, pad: None, z: None };
        let map_card = Instance { id: Id(202), node: Id(22), region: crate::shelf::ID, parent: Some(Id(201)), pos: [0.0; 2], size: None, style: None, pad: None, z: None };

        // 架子上的收集盒单张（kind == group）与单卡
        snap.nodes.insert(Id(30), Node { id: Id(30), kind: KIND.into(), status: Status::Draft, title: "单张".into(), body: String::new(), aliases: vec![] });
        snap.nodes.insert(Id(31), Node { id: Id(31), kind: "note".into(), status: Status::Draft, title: "单卡".into(), body: String::new(), aliases: vec![] });
        let shelf_group = Instance { id: Id(300), node: Id(30), region: crate::shelf::ID, parent: None, pos: [0.0; 2], size: None, style: None, pad: None, z: None };
        let shelf_card = Instance { id: Id(301), node: Id(31), region: crate::shelf::ID, parent: None, pos: [0.0; 2], size: None, style: None, pad: None, z: None };

        snap.instances = vec![main_frame.clone(), main_card.clone(), map_frame.clone(), map_sub.clone(), map_card.clone(), shelf_group.clone(), shelf_card.clone()];
        snap.instances.sort_by_key(|i| i.id);

        assert!(is_board(&snap.nodes[&Id(20)]));
        assert_eq!(map_of(&snap, &main_frame), None);
        assert_eq!(map_of(&snap, &main_card), None);
        assert_eq!(map_of(&snap, &map_frame), Some(Id(200)));
        assert_eq!(map_of(&snap, &map_sub), Some(Id(200)));
        assert_eq!(map_of(&snap, &map_card), Some(Id(200)));
        assert_eq!(map_of(&snap, &shelf_group), None);
        assert_eq!(map_of(&snap, &shelf_card), None);
        assert!(placed(&snap, Id(22)).next().is_some(), "独立地图里的卡应算已摆在白板上");
        assert!(placed(&snap, Id(31)).next().is_none(), "架子上的收集盒单卡不算已摆在白板上");
    }
}
