//! 层级和分支（design/space.md 规则 7）：按实例的空间父级（`instance.parent`）算，不看包含关系——
//! "属于哪个框"只有命令层一个来源（kb-command nest.rs），白板只照 `parent` 画。规则，不画东西。
//! 每个节点只认它的第一个实例（框也是枢纽节点的第一个实例）。根空间的框是根，框里的一层是分支，再往里跟着分支。

use std::collections::HashMap;

use kb_domain::{Id, Snapshot};
use kb_layout::space::DEPTH;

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
        // 同一个框里的名次（分支序号用）和每个实例有没有子项。
        let (mut rank, mut count): (HashMap<usize, usize>, HashMap<usize, usize>) = (HashMap::new(), HashMap::new());
        for i in 0..snap.instances.len() {
            if let Some(p) = parent(i) {
                let c = count.entry(p).or_default();
                rank.insert(i, *c);
                *c += 1;
            }
        }
        let mut tree = Tree::default();
        for (&node, &i) in &first {
            // 沿父级往上走到根空间；数据里万一有环，走到 DEPTH 停下。
            let mut chain = vec![i];
            while let Some(p) = parent(*chain.last().expect("非空")) {
                if chain.len() >= DEPTH || chain.contains(&p) {
                    break;
                }
                chain.push(p);
            }
            tree.level.insert(node, chain.len() - 1);
            let role = match chain.len() {
                1 => count.contains_key(&i).then_some(Role::Root),
                2 => Some(Role::Branch(rank[&i])),
                k => Some(Role::Leaf(rank[&chain[k - 2]])),
            };
            if let Some(r) = role {
                tree.role.insert(node, r);
            }
        }
        tree
    }
}
