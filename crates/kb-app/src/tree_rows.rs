//! 树形选择弹层的数据（纯函数，不画东西）：一棵通用的树 → 屏上要列的行；搜索时是带路径的平铺命中；
//! 键盘移动和折叠。和画法（tree_popup.rs）分开，别处要"选一个节点"（比如移到某处）直接复用。

use std::{collections::HashSet, hash::Hash};

#[derive(Clone, Debug)]
pub struct TreeNode<K> {
    pub key: K,
    pub name: String,
    pub kids: Vec<TreeNode<K>>,
    /// 捷径（最近用过）：树里本来就有，搜索时不再列一遍。
    pub repeat: bool,
    /// 捷径右端的淡字（树里有同名的时候写所在位置）。
    pub note: String,
    /// 分组小标题：只是几个字，点不了，方向键跳过。
    pub heading: bool,
}

impl<K> TreeNode<K> {
    pub fn leaf(key: K, name: impl Into<String>) -> Self {
        Self { key, name: name.into(), kids: Vec::new(), repeat: false, note: String::new(), heading: false }
    }

    /// 分组小标题（也算 repeat：搜索时不列）。
    pub fn heading(key: K, name: impl Into<String>) -> Self {
        Self { repeat: true, heading: true, ..Self::leaf(key, name) }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Row<K> {
    pub key: K,
    pub name: String,
    /// 从根到父的名字（"主白板 / 历史"）；根是空串。
    pub path: String,
    pub depth: usize,
    /// 有子项时：是否展开。
    pub fold: Option<bool>,
    pub repeat: bool,
    pub note: String,
    pub heading: bool,
}

fn join(path: &str, name: &str) -> String {
    if path.is_empty() { name.to_string() } else { format!("{path} / {name}") }
}

/// 展开着的部分，按树的顺序。
pub fn visible<K: Clone + Eq + Hash>(roots: &[TreeNode<K>], closed: &HashSet<K>) -> Vec<Row<K>> {
    fn walk<K: Clone + Eq + Hash>(nodes: &[TreeNode<K>], closed: &HashSet<K>, path: &str, depth: usize, out: &mut Vec<Row<K>>) {
        for n in nodes {
            let fold = (!n.kids.is_empty()).then(|| !closed.contains(&n.key));
            out.push(Row { key: n.key.clone(), name: n.name.clone(), path: path.to_string(), depth, fold, repeat: n.repeat, note: n.note.clone(), heading: n.heading });
            if fold == Some(true) {
                walk(&n.kids, closed, &join(path, &n.name), depth + 1, out);
            }
        }
    }
    let mut out = Vec::new();
    walk(roots, closed, "", 0, &mut out);
    out
}

/// 整棵树（不管折没折）里命中的，平铺、按分数从高到低（同分保持树的顺序）。score 拿到（名字, 带名字的全路径）。
pub fn search<K: Clone + Eq + Hash>(roots: &[TreeNode<K>], score: impl Fn(&str, &str) -> Option<u32>) -> Vec<Row<K>> {
    let mut hits: Vec<(u32, Row<K>)> = visible(roots, &HashSet::new())
        .into_iter()
        .filter(|r| !r.repeat)
        .filter_map(|r| Some((score(&r.name, &join(&r.path, &r.name))?, Row { depth: 0, fold: None, ..r })))
        .collect();
    hits.sort_by(|a, b| b.0.cmp(&a.0));
    hits.into_iter().map(|(_, r)| r).collect()
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Move {
    Up,
    Down,
    /// 左：展开着就收起，否则回到父行。
    Left,
    /// 右：收着就展开，展开着就进第一个子行。
    Right,
}

/// 一次方向键：返回新的光标行；折叠状态直接改 closed。
pub fn step<K: Clone + Eq + Hash>(rows: &[Row<K>], closed: &mut HashSet<K>, at: usize, m: Move) -> usize {
    let Some(row) = rows.get(at) else { return 0 };
    match m {
        Move::Up => rows[..at].iter().rposition(|r| !r.heading).unwrap_or(at),
        Move::Down => (at + 1..rows.len()).find(|&i| !rows[i].heading).unwrap_or(at),
        Move::Left if row.fold == Some(true) => {
            closed.insert(row.key.clone());
            at
        }
        Move::Left => rows[..at].iter().rposition(|r| r.depth < row.depth).unwrap_or(at),
        Move::Right if row.fold == Some(false) => {
            closed.remove(&row.key);
            at
        }
        Move::Right if row.fold == Some(true) => at + 1,
        Move::Right => at,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tree() -> Vec<TreeNode<u32>> {
        let child = TreeNode::leaf(3, "近代史");
        let mid = TreeNode { kids: vec![child], ..TreeNode::leaf(2, "历史") };
        vec![TreeNode { repeat: true, ..TreeNode::leaf(3, "近代史") }, TreeNode { kids: vec![mid], ..TreeNode::leaf(1, "主白板") }, TreeNode::leaf(4, "近代史")]
    }

    #[test]
    fn folding_hides_descendants_and_arrows_walk_the_tree() {
        let mut closed = HashSet::new();
        let rows = visible(&tree(), &closed);
        assert_eq!(rows.iter().map(|r| (r.key, r.depth)).collect::<Vec<_>>(), [(3, 0), (1, 0), (2, 1), (3, 2), (4, 0)]);
        assert_eq!(step(&rows, &mut closed, 3, Move::Left), 2);
        assert_eq!(step(&rows, &mut closed, 1, Move::Right), 2);
        assert_eq!(step(&rows, &mut closed, 1, Move::Left), 1);
        assert_eq!(visible(&tree(), &closed).len(), 3);
        assert_eq!(step(&rows, &mut closed, 4, Move::Down), 4);
    }

    #[test]
    fn search_reaches_folded_rows_once_with_their_path() {
        let hits = search(&tree(), |name, _| name.contains("近代").then_some(1));
        assert_eq!(hits.iter().map(|r| (r.key, r.path.as_str())).collect::<Vec<_>>(), [(3, "主白板 / 历史"), (4, "")]);
    }
}
