//! 地图层级（design/visual.md「按层级显示和地图文字」）：快照 → 每个节点在第几层、哪些"团"要标地名。
//! 规则，不画东西。层级 = 包含关系的深度：主父节点取第一条包含关系，区域是第 0 层，
//! 没有父节点的是第 1 层——除非它和所在区域同名（演示库里的中心主题），那它就是区域本身，算第 0 层。

use std::collections::HashMap;

use kb_domain::{Id, RelationKind, Snapshot};

/// 一团：一个区域，或者一个有子节点的节点连同它下面的所有节点。地名标在它的中心。
pub struct Group {
    /// 稳定 key（过渡、记位置用）。
    pub key: u64,
    pub name: String,
    pub level: usize,
    /// 所在区域（地名颜色取它的色板）。
    pub region: Id,
    /// 团里的节点（含自己），地名位置取它们的平均中心。
    pub members: Vec<Id>,
    /// 名字就是这张卡的标题（有子节点的节点；和区域同名的中心主题）。卡上写着标题时地名不再重复写。
    pub node: Option<Id>,
}

/// 节点在树里的位置（配色用，主题 [tree]）。分支 = 根的直接子节点，后代 = 分支下面的。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Role {
    Root,
    /// 第几个分支（按根连出包含关系的顺序，稳定）。
    Branch(usize),
    /// 属于第几个分支。
    Leaf(usize),
}

#[derive(Default)]
pub struct Tree {
    /// 板上每个节点的层级。
    pub level: HashMap<Id, usize>,
    /// 在树里的节点（有父节点或子节点）的位置；孤立的卡没有。
    pub role: HashMap<Id, Role>,
    pub groups: Vec<Group>,
}

impl Tree {
    pub fn new(snap: &Snapshot) -> Self {
        // 每个节点的第一个实例：位置、区域都按它算（多处摆放的节点只认一处）。
        let mut first: HashMap<Id, Id> = HashMap::new();
        for inst in &snap.instances {
            first.entry(inst.node).or_insert(inst.region);
        }
        let mut parent: HashMap<Id, Id> = HashMap::new();
        // 每个节点的子节点按关系顺序排的名次（分支序号用）。
        let mut rank: HashMap<Id, usize> = HashMap::new();
        let mut count: HashMap<Id, usize> = HashMap::new();
        for r in snap.relations.iter().filter(|r| r.kind == RelationKind::Contains) {
            if !parent.contains_key(&r.to) {
                parent.insert(r.to, r.from);
                let c = count.entry(r.from).or_default();
                rank.insert(r.to, *c);
                *c += 1;
            }
        }
        let same_as_region = |n: Id| {
            let region = first.get(&n).and_then(|r| snap.regions.get(r));
            region.is_some_and(|r| snap.nodes.get(&n).is_some_and(|node| node.title == r.name))
        };

        let mut tree = Tree::default();
        // 每个节点沿主父节点往上走到根：根的层级 + 走过的步数。包含关系应当无环，万一有环就在重复处当根。
        let mut chains: HashMap<Id, Vec<Id>> = HashMap::new();
        for &n in first.keys() {
            let mut chain = vec![n];
            while let Some(&p) = parent.get(chain.last().expect("非空")) {
                if chain.contains(&p) {
                    break;
                }
                chain.push(p);
            }
            let root = *chain.last().expect("非空");
            let base = usize::from(!same_as_region(root));
            tree.level.insert(n, base + chain.len() - 1);
            let role = match chain.len() {
                1 => count.contains_key(&n).then_some(Role::Root),
                2 => Some(Role::Branch(rank[&n])),
                k => Some(Role::Leaf(rank[&chain[k - 2]])),
            };
            if let Some(r) = role {
                tree.role.insert(n, r);
            }
            chains.insert(n, chain);
        }

        // 区域一团；和它同名的根节点就是它自己，不再另标。
        for region in snap.regions.values() {
            let members: Vec<Id> = first.iter().filter(|(_, r)| **r == region.id).map(|(n, _)| *n).collect();
            if !members.is_empty() {
                let node = members.iter().copied().find(|n| !parent.contains_key(n) && same_as_region(*n));
                tree.groups.push(Group { key: region.id.seed(), name: region.name.clone(), level: 0, region: region.id, members, node });
            }
        }
        // 有子节点的节点一团：每个节点加进它所有祖先的团。
        let mut members: HashMap<Id, Vec<Id>> = HashMap::new();
        for chain in chains.values() {
            for &a in chain {
                members.entry(a).or_default().push(chain[0]);
            }
        }
        for (n, list) in members {
            let level = tree.level[&n];
            if list.len() > 1 && level > 0 {
                let name = snap.nodes.get(&n).map(|x| x.title.clone()).unwrap_or_default();
                tree.groups.push(Group { key: n.seed(), name, level, region: first[&n], members: list, node: Some(n) });
            }
        }
        // 顺序固定，避让的结果每帧一样：层级高的先，团大的先。
        tree.groups.sort_by(|a, b| (a.level, b.members.len(), a.key).cmp(&(b.level, a.members.len(), b.key)));
        tree
    }
}
