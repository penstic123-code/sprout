//! 目录视图右边列什么（纯函数，不画东西）：左边选中的那一格和它下面各层各一节，节和左边那棵树一一对应、同一个顺序。
//! 选的是白板（树是 board_picker.rs `forest` 那一份）：卡归到离它最近的、树里列着的那块白板：没名字的框树里不列，它里面的卡跟着提上来。
//! 节里按读的顺序排（play_order.rs）；一张卡都没有的节不出。

use std::collections::{HashMap, HashSet};

use kb_domain::{Id, Snapshot, board};

use crate::{
    board_list::imports,
    board_picker::{self, Key},
    play_order::reading_order,
    tree_rows::TreeNode,
};

/// 左边树里的一格：一块白板，或"导入的资料"里的一层（imports.rs 的键）。
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum Spot {
    Board(Key),
    Import(u64),
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Card {
    pub node: Id,
    /// 在白板上的哪个实例："在白板上看"和"移到…"认它。白板节里就是那一张；导入节里是最早摆的那处，还没上板是 None。
    pub inst: Option<Id>,
    /// 勾选认它：白板节按实例（同一张卡摆两处各勾各的），导入节按节点。
    pub key: Id,
}

#[derive(Debug, PartialEq)]
pub struct Section {
    pub key: Spot,
    /// 所选那一层用自己的名字；下面的各层写从它往下的路径（"历史 / 近代史"）。
    pub title: String,
    pub cards: Vec<Card>,
}

/// 白板树套上 `Spot`，后面接"导入的资料"那一枝（没导入过任何东西就没有）。
pub fn tree(boards: &[TreeNode<Key>], imported: Option<&imports::Folder>) -> Vec<TreeNode<Spot>> {
    fn board(n: &TreeNode<Key>) -> TreeNode<Spot> {
        TreeNode { kids: n.kids.iter().map(board).collect(), ..TreeNode::leaf(Spot::Board(n.key), n.name.clone()) }
    }
    fn folder(f: &imports::Folder) -> TreeNode<Spot> {
        TreeNode { kids: f.kids.iter().map(folder).collect(), note: f.note.clone(), ..TreeNode::leaf(Spot::Import(f.key), f.name.clone()) }
    }
    boards.iter().map(board).chain(imported.map(folder)).collect()
}

/// 导入那一枝里选中的一层和它下面的各节。同一张卡摆了几处认最早摆的那处。
pub fn imported(snap: &Snapshot, root: &imports::Folder, at: u64) -> Vec<Section> {
    let Some(at) = imports::find(root, at) else { return Vec::new() };
    let mut first: HashMap<Id, Id> = HashMap::new();
    for i in &snap.instances {
        first.entry(i.node).or_insert(i.id);
    }
    imports::sections(at)
        .into_iter()
        .map(|(key, title, nodes)| {
            let cards = nodes.iter().map(|&node| Card { node, inst: first.get(&node).copied(), key: node }).collect();
            Section { key: Spot::Import(key), title, cards }
        })
        .collect()
}

pub fn find(roots: &[TreeNode<Key>], key: Key) -> Option<&TreeNode<Key>> {
    roots.iter().find_map(|n| if n.key == key { Some(n) } else { find(&n.kids, key) })
}

/// roots：整棵树；at：选中的那块；row：中心上下差多少以内算同一行。
pub fn sections(snap: &Snapshot, roots: &[TreeNode<Key>], at: Key, row: f64) -> Vec<Section> {
    let (Some(top), Some(space)) = (find(roots, at), board_picker::space_of(snap, at)) else { return Vec::new() };
    fn walk(n: &TreeNode<Key>, title: String, below: &str, out: &mut Vec<Section>) {
        out.push(Section { key: Spot::Board(n.key), title, cards: Vec::new() });
        for k in &n.kids {
            let path = if below.is_empty() { k.name.clone() } else { format!("{below} / {}", k.name) };
            walk(k, path.clone(), &path, out);
        }
    }
    let mut out = Vec::new();
    walk(top, top.name.clone(), "", &mut out);
    // 框实例 → 第几节（根空间的白板那一节没有框）。
    let frames: HashMap<Id, usize> = out.iter().enumerate().filter_map(|(k, s)| match s.key {
        Spot::Board(key @ Key::Board(id)) if snap.instance(id).is_some() => Some((board_picker::space_of(snap, key).and_then(|s| s.parent()), k)),
        _ => None,
    }).filter_map(|(f, k)| Some((f?, k))).collect();
    let parents: HashSet<Id> = snap.instances.iter().filter_map(|i| i.parent).collect();
    let mut cards: Vec<Vec<([f64; 2], (Id, Id))>> = out.iter().map(|_| Vec::new()).collect();
    for i in snap.instances.iter().filter(|i| i.region == space.region()) {
        // 框是白板，不是卡。
        if parents.contains(&i.id) || snap.nodes.get(&i.node).is_none_or(board::is_board) {
            continue;
        }
        let under = kb_layout::space::ancestors(snap, i.id).skip(1).find_map(|a| frames.get(&a.id).copied());
        // 根空间的白板：哪个框都不在的卡归它自己那一节（第 0 节）。
        if let Some(k) = under.or_else(|| space.parent().is_none().then_some(0)) {
            cards[k].push((i.pos, (i.id, i.node)));
        }
    }
    for (s, mut c) in out.iter_mut().zip(cards) {
        reading_order(&mut c, row);
        s.cards = c.into_iter().map(|(_, (inst, node))| Card { node, inst: Some(inst), key: inst }).collect();
    }
    out.retain(|s| !s.cards.is_empty());
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use kb_domain::{Instance, Node, Region, Status};

    #[test]
    fn each_sub_board_is_a_section_and_unnamed_frames_fold_into_their_parent() {
        let mut snap = Snapshot::default();
        snap.regions.insert(Id(1), Region { id: Id(1), name: "main".into(), bounds: [0.0; 4], style: None, page: None });
        let mut put = |n: u128, kind: &str, title: &str, parent: Option<u128>, pos: [f64; 2]| {
            snap.nodes.insert(Id(n), Node { id: Id(n), kind: kind.into(), status: Status::Confirmed, title: title.into(), body: String::new(), aliases: vec![] });
            snap.instances.push(Instance { id: Id(n + 100), node: Id(n), region: Id(1), parent: parent.map(|p| Id(p + 100)), pos, size: None, style: None, pad: None, z: None });
        };
        put(2, "note", "右", None, [500.0, 0.0]);
        put(3, "note", "左", None, [0.0, 10.0]);
        put(4, board::KIND, "历史", None, [0.0, 900.0]);
        put(5, board::KIND, "近代史", Some(4), [0.0, 0.0]);
        put(6, "note", "鸦片战争", Some(5), [0.0, 0.0]);
        put(7, board::KIND, "", Some(4), [0.0, 500.0]);
        put(8, "note", "没名字的框里的卡", Some(7), [0.0, 0.0]);
        put(9, board::KIND, "空白板", None, [900.0, 900.0]);
        let roots = board_picker::forest(&snap, None);
        let got = |at| sections(&snap, &roots, at, 40.0).into_iter().map(|s| (s.title, s.cards.into_iter().map(|c| c.node.0).collect::<Vec<_>>())).collect::<Vec<_>>();
        let want = |v: &[(&str, &[u128])]| v.iter().map(|(t, c)| (t.to_string(), c.to_vec())).collect::<Vec<_>>();
        assert_eq!(got(Key::Main), want(&[("主白板", &[3, 2]), ("历史", &[8]), ("历史 / 近代史", &[6])]));
        assert_eq!(got(Key::Board(Id(104))), want(&[("历史", &[8]), ("近代史", &[6])]));
        assert_eq!(got(Key::Board(Id(109))), want(&[]));
    }
}
