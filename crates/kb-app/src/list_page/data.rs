//! 目录页的数据：从快照读出目录（白板 → 框 → 子框，层级只认 tree_view.rs 的 `children`）和选中那一层里的卡。
//! 都是按快照版本算一次的纯函数，页面每帧只读结果；卡列表只存实例 id，画谁、量谁在 mod.rs / place.rs。

use std::collections::{HashMap, HashSet};

use kb_domain::{Id, Snapshot};

use crate::tree_view::children;

/// 选中的一层：最近的卡（没选目录时）、一块白板、一个框。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Sel {
    Recent,
    Region(Id),
    Frame(Id),
}

/// 目录的一行（先序摊平：`end` 是这一行的子树结束后的下标，收起时直接跳过去）。
pub struct Entry {
    pub at: Sel,
    pub depth: usize,
    pub label: String,
    /// 这一层里一共几张卡（框里的框也算，框本身不算）。
    pub count: usize,
    pub end: usize,
}

impl Entry {
    pub fn has_kids(&self, i: usize) -> bool {
        self.end > i + 1
    }
}

#[derive(Default)]
pub struct Model {
    pub entries: Vec<Entry>,
    kids: HashMap<Option<Id>, Vec<Id>>,
    /// 目录里列出的卡（白板里的叶子实例）；页面和系统区域里的不在。
    listed: HashSet<Id>,
}

impl Model {
    pub fn build(snap: &Snapshot) -> Model {
        let tree = children(snap);
        let kids: HashMap<Option<Id>, Vec<Id>> = tree.iter().map(|(k, v)| (*k, v.iter().map(|i| i.id).collect())).collect();
        let mut m = Model { entries: vec![Entry { at: Sel::Recent, depth: 0, label: String::new(), count: 0, end: 1 }], kids, listed: HashSet::new() };
        // 根空间的子项按所在白板分开；没有页面标记的区域才是白板，没有任何东西的白板不列。
        let mut roots: HashMap<Id, Vec<Id>> = HashMap::new();
        for i in tree.get(&None).into_iter().flatten().filter(|i| snap.regions.get(&i.region).is_some_and(|r| r.page.is_none())) {
            roots.entry(i.region).or_default().push(i.id);
        }
        let mut regions: Vec<Id> = roots.keys().copied().collect();
        regions.sort();
        let mut total = 0;
        for r in regions {
            let at = m.entries.len();
            m.entries.push(Entry { at: Sel::Region(r), depth: 0, label: snap.regions[&r].name.clone(), count: 0, end: 0 });
            let n: usize = roots[&r].iter().map(|c| m.walk(snap, *c, 1)).sum();
            m.entries[at].count = n;
            m.entries[at].end = m.entries.len();
            total += n;
        }
        m.entries[0].count = total;
        m
    }

    /// 实例 `id` 和它下面的一层层：框进目录，叶子是一张卡。返回它里面一共几张卡。
    fn walk(&mut self, snap: &Snapshot, id: Id, depth: usize) -> usize {
        let Some(kids) = self.kids.get(&Some(id)).cloned() else {
            self.listed.insert(id);
            return 1;
        };
        let at = self.entries.len();
        let label = snap.instance(id).and_then(|i| snap.nodes.get(&i.node)).map_or_else(String::new, |n| n.title.clone());
        self.entries.push(Entry { at: Sel::Frame(id), depth, label, count: 0, end: 0 });
        let n: usize = kids.iter().map(|c| self.walk(snap, *c, depth + 1)).sum();
        self.entries[at].count = n;
        self.entries[at].end = self.entries.len();
        n
    }

    pub fn find(&self, at: Sel) -> Option<&Entry> {
        self.entries.iter().find(|e| e.at == at)
    }

    /// 没收起的行（下标）：收起的行的子树整段跳过。
    pub fn visible(&self, open: &HashSet<Sel>) -> Vec<usize> {
        let (mut out, mut i) = (Vec::new(), 0);
        while i < self.entries.len() {
            out.push(i);
            let e = &self.entries[i];
            i = if open.contains(&e.at) { i + 1 } else { e.end };
        }
        out
    }

    /// 选中那一层里的卡（实例 id），新的在前（id 按时间递增，卡的节点 id 倒着排）。
    pub fn cards(&self, snap: &Snapshot, at: Sel) -> Vec<Id> {
        let mut out = Vec::new();
        let mut stack: Vec<Id> = match at {
            Sel::Recent => self.kids.get(&None).cloned().unwrap_or_default(),
            Sel::Region(r) => self.kids.get(&None).into_iter().flatten().copied().filter(|i| snap.instance(*i).is_some_and(|x| x.region == r)).collect(),
            Sel::Frame(f) => self.kids.get(&Some(f)).cloned().unwrap_or_default(),
        };
        while let Some(i) = stack.pop() {
            match self.kids.get(&Some(i)) {
                Some(k) => stack.extend(k),
                None => out.push(i),
            }
        }
        out.retain(|i| self.listed.contains(i));
        out.sort_by_key(|i| std::cmp::Reverse(snap.instance(*i).map(|x| x.node)));
        out
    }
}

#[cfg(test)]
mod tests {
    use kb_domain::{Instance, Node, region::Region};

    use super::*;

    fn id(n: u128) -> Id {
        Id(n << 80 | n)
    }

    /// 白板 1：框 10 里有框 11（卡 3、4）和卡 2；根上还有卡 1。系统页面（有 page 标记）里的卡不列。
    fn snap() -> Snapshot {
        let mut s = Snapshot::default();
        s.regions.insert(id(1), Region { id: id(1), name: "白板".into(), bounds: [0.0; 4], style: None, page: None });
        s.regions.insert(id(9), Region { id: id(9), name: "页".into(), bounds: [0.0; 4], style: None, page: Some(String::new()) });
        for (n, region, parent) in [(1, 1, None), (10, 1, None), (11, 1, Some(10)), (2, 1, Some(10)), (3, 1, Some(11)), (4, 1, Some(11)), (5, 9, None)] {
            s.nodes.insert(id(n), Node { id: id(n), kind: "note".into(), status: Default::default(), title: format!("n{n}"), body: String::new(), aliases: Vec::new() });
            s.instances.push(Instance { id: id(n), node: id(n), region: id(region), parent: parent.map(id), pos: [n as f64, 0.0], size: None, style: None, pad: None });
        }
        s.instances.sort_by_key(|i| i.id);
        s
    }

    #[test]
    fn directory_and_cards() {
        let s = snap();
        let m = Model::build(&s);
        // 最近、白板、框 10、框 11；页面里的卡和白板外的不进目录，框本身不算卡。
        let ats: Vec<Sel> = m.entries.iter().map(|e| e.at).collect();
        assert_eq!(ats, [Sel::Recent, Sel::Region(id(1)), Sel::Frame(id(10)), Sel::Frame(id(11))]);
        assert_eq!(m.entries.iter().map(|e| e.count).collect::<Vec<_>>(), [4, 4, 3, 2]);
        // 全收起只剩最近和白板；展开白板和框 10 才看到框 11。
        assert_eq!(m.visible(&HashSet::new()), [0, 1]);
        assert_eq!(m.visible(&HashSet::from([Sel::Region(id(1)), Sel::Frame(id(10))])), [0, 1, 2, 3]);
        // 卡新的在前；选框 10 包括它里面的框里的卡。
        assert_eq!(m.cards(&s, Sel::Recent), [id(4), id(3), id(2), id(1)]);
        assert_eq!(m.cards(&s, Sel::Frame(id(10))), [id(4), id(3), id(2)]);
        assert_eq!(m.cards(&s, Sel::Frame(id(11))), [id(4), id(3)]);
    }
}
