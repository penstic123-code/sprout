//! 层级和分支（design/space.md 规则 7）：按实例的空间父级（`instance.parent`）算，不看包含关系——
//! "属于哪个框"只有命令层一个来源（kb-command nest.rs），白板只照 `parent` 画。规则，不画东西。
//! 每个节点只认它的第一个实例（框也是枢纽节点的第一个实例）。根空间的框是根，框里的一层是分支，再往里跟着分支。

use std::collections::HashMap;

use kb_domain::{Id, Snapshot};
use kb_layout::space::chain;

/// 节点在层级里的位置（配色用，主题 [tree]）。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Role {
    Root,
    /// 第几个分支（同一个框里按快照顺序，稳定）。
    Branch(usize),
    /// 属于第几个分支。
    Leaf(usize),
}

#[derive(Default)]
pub struct Tree {
    /// 每个节点嵌在第几层框里（根空间是 0）。
    pub level: HashMap<Id, usize>,
    /// 在层级里的节点（有框或在框里）的位置；根空间里孤立的卡没有。
    pub role: HashMap<Id, Role>,
}

impl Tree {
    pub fn new(snap: &Snapshot) -> Self {
        let mut first: HashMap<Id, usize> = HashMap::new();
        for (i, inst) in snap.instances.iter().enumerate() {
            first.entry(inst.node).or_insert(i);
        }
        let by_id: HashMap<Id, usize> = snap.instances.iter().enumerate().map(|(i, x)| (x.id, i)).collect();
        let parent = |i: usize| snap.instances[i].parent.as_ref().and_then(|p| by_id.get(p)).copied();
        // 统计每个实例有没有子项（决定它是不是框）。
        let mut count: HashMap<usize, usize> = HashMap::new();
        for i in 0..snap.instances.len() {
            if let Some(p) = parent(i) {
                *count.entry(p).or_default() += 1;
            }
        }
        let is_board = |i: usize| {
            count.contains_key(&i)
                || snap.nodes.get(&snap.instances[i].node).is_some_and(kb_domain::board::is_board)
        };
        let mut tree = Tree::default();
        for (&node, &i) in &first {
            // 沿父级往上走到根空间（kb-layout `chain`，数据里万一有环也会停）。
            let chain: Vec<usize> = chain(Some(i), &parent).collect();
            tree.level.insert(node, chain.len() - 1);
            // 白板颜色唯一服从自身显式 tint/fill → 默认纸面，不再因嵌套深度在 Role::Root 与 Role::Branch 之间自动变色/褪色。
            if is_board(i) {
                tree.role.insert(node, Role::Root);
            }
        }
        tree
    }
}

#[cfg(test)]
mod tests {
    use kb_domain::{Instance, Node, Status};

    use super::*;

    /// P1-1：无论子白板嵌套几层，所有白板一律获得 Role::Root，不因嵌套深度被自动染成不同分支色。
    #[test]
    fn nested_boards_keep_root_role_regardless_of_depth() {
        let node = |id: u128, kind: &str| (Id(id), Node { id: Id(id), kind: kind.into(), status: Status::Confirmed, title: format!("n{id}"), body: String::new(), aliases: Vec::new() });
        let inst = |id: u128, parent: Option<u128>| Instance { id: Id(id), node: Id(id), region: Id(1), parent: parent.map(Id), pos: [0.0, 0.0], size: None, style: None, pad: None, z: None };
        let snap = Snapshot {
            nodes: [node(10, "group"), node(11, "group"), node(12, "group"), node(13, "note")].into(),
            instances: vec![inst(10, None), inst(11, Some(10)), inst(12, Some(11)), inst(13, Some(12))],
            ..Snapshot::default()
        };
        let tree = Tree::new(&snap);
        assert_eq!(tree.role.get(&Id(10)), Some(&Role::Root));
        assert_eq!(tree.role.get(&Id(11)), Some(&Role::Root));
        assert_eq!(tree.role.get(&Id(12)), Some(&Role::Root));
        assert_eq!(tree.role.get(&Id(13)), None, "普通卡片不应分配树角色色");
    }
}
