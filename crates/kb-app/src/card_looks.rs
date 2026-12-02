//! 卡面的样式覆盖缓存（收集盒页、白板托盘、白板列表三处画 `card_face` 共用）：一张卡画哪份实例样式（架子上的优先），
//! 实例里存的是 TOML 文本——以前每帧每张卡线性扫全部实例、再解析一遍 TOML。现在按（快照版本，主题版本）建一次「卡 → 实例」下标，
//! 样式按需解析一次、同一版本里沿用。页面持有一份，每帧先 `sync`，再把 `&Looks` 交给 `card_face::Paint`。

use std::cell::{Cell, RefCell};
use std::collections::HashMap;

use kb_domain::{Id, Snapshot};
use kb_theme::{NodePatch, Theme};

#[derive(Default)]
pub struct Looks {
    key: Cell<Option<(u64, u64)>>,
    /// 卡 → 它在 `snap.instances` 里的下标（架子上的优先，没有就取第一个）。
    index: RefCell<Option<HashMap<Id, usize>>>,
    /// 实例 id → 解析好的样式覆盖（没写或写坏了是 None）。
    patches: RefCell<HashMap<Id, Option<NodePatch>>>,
}

impl Looks {
    /// 快照或主题换了版本就清空。
    pub fn sync(&self, snap: &Snapshot, theme: &Theme) {
        let key = Some((snap.rev, theme.version));
        if self.key.replace(key) != key {
            self.index.take();
            self.patches.borrow_mut().clear();
        }
    }

    /// 卡自己的样式覆盖：取它所在的实例（架子上的优先）。
    pub fn of_card(&self, snap: &Snapshot, theme: &Theme, node: Id) -> Option<NodePatch> {
        let at = *self.index.borrow_mut().get_or_insert_with(|| {
            let mut m: HashMap<Id, usize> = HashMap::new();
            for (k, i) in snap.instances.iter().enumerate() {
                let held = kb_domain::shelf::holds(i);
                match m.get(&i.node) {
                    Some(&at) if kb_domain::shelf::holds(&snap.instances[at]) || !held => {}
                    _ => {
                        m.insert(i.node, k);
                    }
                }
            }
            m
        }).get(&node)?;
        self.of_instance(snap, theme, snap.instances[at].id)
    }

    /// 某个实例（白板框）的样式覆盖。
    pub fn of_instance(&self, snap: &Snapshot, theme: &Theme, inst: Id) -> Option<NodePatch> {
        self.patches.borrow_mut().entry(inst).or_insert_with(|| snap.instance(inst)?.style.as_deref().and_then(|raw| theme.parse_patch(raw).ok())).clone()
    }
}
