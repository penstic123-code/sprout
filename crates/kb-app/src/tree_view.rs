//! 树状图（design/space.md 规则 5，roadmap P10 包 ⑤）：把当前空间的两层（空间里的子项，加框里的子项）临时排成从左往右的树，
//! 白板按这份临时位置画（和聚焦同一个通道：`Focus`，`shift` 过渡过去），父子线在 kb-scene `tree_lines.rs`。
//! 临时位置只在内存里，不写库；关掉就回到快照里的位置。排布交后台线程（background.rs），排好之前照旧画原来的；
//! 换了空间、快照或主题就重排，排好的是别的空间的就不用（坐标不是同一套）。

use std::sync::Arc;

use kb_domain::{Id, Instance, Snapshot};
use kb_layout::{space::Item, tree};
use kb_scene::ui::Focus;
use kb_theme::Theme;

use crate::{background::Latest, spotlight::Here};

/// 排布的依据：（快照号、主题版本、当前空间）。
type Key = (u64, u64, Option<Id>);

#[derive(Default)]
pub struct TreeView {
    pub on: bool,
    /// 排好的一份和它是给哪个空间排的。
    temp: Option<(Option<Id>, Focus)>,
    work: Latest<(Key, Focus)>,
    /// 最近一次交去后台的依据。
    asked: Option<Key>,
    /// 交了还没取回的数。
    waiting: usize,
}

impl TreeView {
    pub fn toggle(&mut self) {
        self.on = !self.on;
    }

    /// 当前空间 `space` 的树状图位置（还没排好，或排的是别的空间，就是 None）。
    pub fn view(&self, space: Option<Id>) -> Option<&Focus> {
        self.temp.as_ref().filter(|(s, _)| self.on && *s == space).map(|(_, f)| f)
    }

    pub fn busy(&self) -> bool {
        self.waiting > 0
    }

    /// 每帧一次：取后台排好的；开着且依据变了就重排；关了就丢掉。
    pub fn sync(&mut self, snap: &Arc<Snapshot>, theme: &Theme, here: Here) {
        if let Some(done) = self.work.take() {
            self.waiting = 0;
            let ((_, _, space), focus) = Arc::unwrap_or_clone(done);
            self.temp = Some((space, focus));
        }
        if !self.on {
            self.temp = None;
            self.asked = None;
            return;
        }
        let key = (snap.rev, theme.version, here.0);
        if self.asked == Some(key) {
            return;
        }
        self.asked = Some(key);
        self.waiting += 1;
        let (snap, gap, geometry) = (snap.clone(), theme.edge.tree_space, here.1.geometry);
        self.work.submit(move || (key, arrange(&snap, key.2, gap, geometry)));
    }
}

/// 空间 `here` 的子项为第一层、其中框的子项为第二层，排成树；整棵树的中心对齐第一层原来的中心（用户本来看着的地方）。
fn arrange(snap: &Snapshot, here: Option<Id>, gap: [f64; 2], geometry: kb_layout::space::Geometry) -> Focus {
    let items: Vec<Item> = snap.instances.iter().map(|i| Item { id: i.id, parent: i.parent, pos: i.pos, size: i.size }).collect();
    let spaces = kb_layout::space::Spaces::new(&items, geometry);
    // 兄弟的上下顺序：照它们原来的位置（先上后下、先左后右），同位置按 id，同样的数据永远同样的排法。
    let kids = |parent: Option<Id>| {
        let mut v: Vec<&Instance> = snap.instances.iter().filter(|i| i.parent == parent && snap.nodes.contains_key(&i.node)).collect();
        v.sort_by(|a, b| a.pos[1].total_cmp(&b.pos[1]).then(a.pos[0].total_cmp(&b.pos[0])).then(a.id.cmp(&b.id)));
        v
    };
    let first = kids(here);
    let mut nodes = Vec::new();
    for i in &first {
        nodes.push(tree::Node { id: i.id, parent: None, size: spaces.size_or(i.id, i.size) });
        if spaces.frame(i.id).is_some() {
            nodes.extend(kids(Some(i.id)).into_iter().map(|c| tree::Node { id: c.id, parent: Some(i.id), size: spaces.size_or(c.id, c.size) }));
        }
    }
    let at = tree::run(&nodes, gap);
    // 对齐：树的外框中心 → 第一层原来位置的外框中心。
    let center = |pts: &mut dyn Iterator<Item = [f64; 2]>| {
        let (lo, hi) = pts.fold(([f64::MAX; 2], [f64::MIN; 2]), |(lo, hi), p| ([lo[0].min(p[0]), lo[1].min(p[1])], [hi[0].max(p[0]), hi[1].max(p[1])]));
        [(lo[0] + hi[0]) / 2.0, (lo[1] + hi[1]) / 2.0]
    };
    let (from, to) = (center(&mut at.iter().map(|(_, p)| *p)), center(&mut first.iter().map(|i| i.pos)));
    Focus { at: at.into_iter().map(|(id, p)| (id, [p[0] - from[0] + to[0], p[1] - from[1] + to[1]])).collect(), tree: true }
}
