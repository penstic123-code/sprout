//! 浮条要知道的选区：是卡、是区域，还是混选；要改的是哪几个实例；它们此刻的颜色、卡面、边框……（都一样就是那个值，不一样就是 None）。
//! 解析覆盖文本只在（主题版本、快照版本、选中的集合）变了时做一次：一大片框选也不每帧解析。

use std::collections::HashSet;

use kb_domain::{Id, Snapshot, deck, prop};
use kb_scene::Board;
use kb_theme::{NodePatch, Theme};

/// 选区里是什么：决定一级出哪几颗钮。
#[derive(Clone, Copy, Default, PartialEq, Eq, Debug)]
pub enum Mode {
    #[default]
    Cards,
    Frames,
    Mixed,
}

/// 一个键此刻的值：选中的几张都一样就是 Some(那个值，没写 = None)，不一样就是 None（钮上不标）。
pub type Value = Option<Option<String>>;

#[derive(Default)]
pub struct Sel {
    key: Option<(u64, u64)>,
    selected: HashSet<Id>,
    /// 要改的：选中的实例。
    pub targets: HashSet<Id>,
    /// 每个要改的实例现在的覆盖文本（预览在它上面再做一下，不写库）。
    pub styles: Vec<(Id, Option<String>)>,
    pub mode: Mode,
    pub tint: Value,
    pub face: Value,
    pub border: Value,
    pub heading: Value,
    pub text: Value,
    pub frame: Value,
    pub glyph: Value,
    /// 留白档：选中的都一样就是 Some(档，None = 标准)，不一样就是 None。
    pub pad: Option<Option<u8>>,
    /// 选中的卡都锁着 / 都是闪卡。
    pub locked: bool,
    pub flash: bool,
    /// 只选了一个时它是谁（连线、聚焦、进入要）。
    pub single: Option<Id>,
}

/// 几个值都一样就是它，不一样（或一个都没有）就是 None。
fn same<T: PartialEq>(mut it: impl Iterator<Item = T>) -> Option<T> {
    let first = it.next()?;
    it.all(|v| v == first).then_some(first)
}

impl Sel {
    /// 重新读一遍选区；返回选中的集合是不是换了（换了浮条回一级）。
    pub fn refresh(&mut self, snap: &Snapshot, theme: &Theme, board: &Board, selected: &HashSet<Id>) -> bool {
        let key = Some((theme.version, snap.rev));
        let moved = self.selected != *selected;
        if self.key == key && !moved {
            return false;
        }
        self.key = key;
        self.selected.clone_from(selected);
        // 只看选中的几张（按 id 二分），框不框读白板缓存，不扫全部实例。
        let picked: Vec<_> = selected.iter().filter_map(|&id| snap.instance(id)).collect();
        self.targets = picked.iter().map(|i| i.id).collect();
        self.styles = picked.iter().map(|i| (i.id, i.style.clone())).collect();
        let frames = picked.iter().filter(|i| board.is_frame(i.id)).count();
        self.mode = match frames {
            0 => Mode::Cards,
            n if n == picked.len() => Mode::Frames,
            _ => Mode::Mixed,
        };
        let patches: Vec<NodePatch> = picked.iter().map(|i| i.style.as_deref().and_then(|t| theme.parse_patch(t).ok()).unwrap_or_default()).collect();
        let pick = |f: fn(&NodePatch) -> &Option<String>| same(patches.iter().map(|p| f(p).clone()));
        self.tint = pick(|p| &p.tint);
        self.face = pick(|p| &p.face);
        self.border = pick(|p| &p.border);
        self.heading = pick(|p| &p.heading);
        self.text = pick(|p| &p.text);
        self.frame = pick(|p| &p.frame);
        self.glyph = pick(|p| &p.glyph);
        self.pad = same(picked.iter().map(|i| i.pad));
        self.locked = !picked.is_empty() && picked.iter().all(|i| prop::flag(snap, i.node, prop::LOCKED));
        self.flash = !picked.is_empty() && picked.iter().all(|i| snap.nodes.get(&i.node).is_some_and(|n| deck::mark(snap, n) == Some(deck::Mark::Card)));
        self.single = (picked.len() == 1).then(|| picked[0].id);
        moved
    }
}
