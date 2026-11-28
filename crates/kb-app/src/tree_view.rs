//! 树状图（design/space.md 规则 5，roadmap P10 包 ⑤）：把当前空间的两层（空间里的子项，加框里的子项）临时排成从左往右的树，
//! 白板按这份临时位置画（和聚焦同一个通道：`Focus`，`shift` 过渡过去），父子线在 kb-scene `tree_lines.rs`。
//! 临时位置只在内存里，不写库；关掉就回到快照里的位置。排布交后台线程（background.rs 的 `Keyed`），
//! 排好之前照旧画原来的；key = （快照号、主题版本、当前空间、框的几何），不等于现在的就丢掉，所以不会先闪一下过期的。

use std::{collections::HashMap, sync::Arc};

use kb_domain::{Id, Instance, Snapshot};
use kb_layout::{space::Geometry, tree};
use kb_scene::ui::Focus;
use kb_theme::Theme;

use crate::{background::Keyed, spotlight::Here};

type Key = (u64, u64, Option<Id>, Geometry);

#[derive(Default)]
pub struct TreeView {
    pub on: bool,
    /// 排好的一份和它是给哪个空间排的。
    temp: Option<(Option<Id>, Focus)>,
    work: Keyed<Key, Focus>,
    /// 最近一次交去后台的 key。
    asked: Option<Key>,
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
        self.work.busy()
    }

    /// 每帧一次：取后台排好的；开着且 key 变了就重排；关了就丢掉。算好后通过 wake 唤醒窗口，避免满帧轮询。
    pub fn sync(&mut self, snap: &Arc<Snapshot>, theme: &Theme, here: Here, wake: impl FnOnce() + Send + 'static) {
        let key = (snap.rev, theme.version, here.0, here.1.geometry);
        if let Some(f) = self.work.take(&key) {
            self.temp = Some((here.0, f));
        }
        if !self.on {
            self.temp = None;
            self.asked = None;
            return;
        }
        if self.asked.as_ref() == Some(&key) {
            return;
        }
        self.asked = Some(key);
        let (snap, gap) = (snap.clone(), theme.edge.tree_space);
        self.work.submit_waking(key, move || arrange(&snap, key.2, gap, key.3), wake);
    }
}

/// 空间 `here` 的子项为第一层、其中框的子项为第二层，排成树；整棵树的中心对齐第一层原来的中心（用户本来看着的地方）。
fn arrange(snap: &Snapshot, here: Option<Id>, gap: [f64; 2], geometry: Geometry) -> Focus {
    let spaces = kb_layout::space::Spaces::of(snap, geometry);
    let kids = children(snap);
    let first = kids.get(&here).map_or(&[][..], Vec::as_slice);
    let mut nodes = Vec::new();
    for i in first {
        nodes.push(tree::Node { id: i.id, parent: None, size: spaces.size(i.id) });
        if spaces.frame(i.id).is_some() {
            let inside = kids.get(&Some(i.id)).into_iter().flatten().filter(|c| c.id != i.id);
            nodes.extend(inside.map(|c| tree::Node { id: c.id, parent: Some(i.id), size: spaces.size(c.id) }));
        }
    }
    let at = tree::run(&nodes, gap);
    // 对齐：树的外框中心 → 第一层原来位置的外框中心。
    let center = |pts: &mut dyn Iterator<Item = [f64; 2]>| {
        let (lo, hi) = pts.fold(([f64::MAX; 2], [f64::MIN; 2]), |(lo, hi), p| ([lo[0].min(p[0]), lo[1].min(p[1])], [hi[0].max(p[0]), hi[1].max(p[1])]));
        [(lo[0] + hi[0]) / 2.0, (lo[1] + hi[1]) / 2.0]
    };
    let (from, to) = (center(&mut at.iter().map(|(_, p)| *p)), center(&mut first.iter().map(|i| i.pos)));
    Focus::new(at.into_iter().map(|(id, p)| (id, [p[0] - from[0] + to[0], p[1] - from[1] + to[1]])).collect(), true)
}

/// 父 → 子表（父是框的实例 id，None = 根空间），一趟建好；框 = 在表里有子项的实例。树状图和目录页（list_page/）的层级只有这一份。
/// 兄弟的上下顺序：照它们原来的位置（先上后下、先左后右），同位置按 id，同样的数据永远同样的排法。
pub fn children(snap: &Snapshot) -> HashMap<Option<Id>, Vec<&Instance>> {
    let mut kids: HashMap<Option<Id>, Vec<&Instance>> = HashMap::new();
    for i in snap.instances.iter().filter(|i| snap.nodes.contains_key(&i.node)) {
        kids.entry(i.parent).or_default().push(i);
    }
    for v in kids.values_mut() {
        v.sort_by(|a, b| a.pos[1].total_cmp(&b.pos[1]).then(a.pos[0].total_cmp(&b.pos[0])).then(a.id.cmp(&b.id)));
    }
    kids
}
