//! 浮条要知道的选区：是卡、是区域，还是混选；要改的是哪几个实例；它们此刻的颜色、卡面、边框……（都一样就是那个值，不一样就是 None）。
//! 解析覆盖文本只在（主题版本、快照版本、选中的集合）变了时做一次：一大片框选也不每帧解析。

use std::collections::HashSet;

use kb_domain::{Id, Snapshot, deck, prop};
use kb_scene::Board;
use kb_theme::{Lod, NodePatch, Theme};

/// 选区里是什么：决定一级出哪几颗钮。
#[derive(Clone, Copy, Default, PartialEq, Eq, Debug)]
pub enum Mode {
    #[default]
    Cards,
    Frames,
    Mixed,
    Portal,
}

/// 一个键此刻的值：选中的几张都一样就是 Some(那个值，没写 = None)，不一样就是 None（钮上不标）。
pub type Value = Option<Option<String>>;

#[derive(Default)]
pub struct Sel {
    key: Option<(u64, u64)>,
    /// 每次真正重算选区时递增，供浮条缓存二级选项与一级缩样（鼠标悬停移动时不重复合并主题样式）。
    pub serial: u64,
    selected: HashSet<Id>,
    /// 要改的：选中的实例。
    pub targets: HashSet<Id>,
    /// 每个要改的实例现在的覆盖文本（预览在它上面再做一下，不写库）。
    pub styles: Vec<(Id, Option<String>)>,
    pub mode: Mode,
    pub tint: Value,
    pub face: Value,
    pub heading: Value,
    pub hl_tint: Value,
    pub skin: Value,
    pub text: Value,
    pub frame: Value,
    pub cover: Value,
    /// 选中的卡都锁着 / 都是闪卡。
    pub locked: bool,
    pub flash: bool,
    /// 只选了一个时它是谁（连线、聚焦要）。
    pub single: Option<Id>,
    /// 选中的卡有没有和同一层的别的卡叠在一起（"放到底层"只在叠着时才有用）。
    pub overlaps: bool,
    /// 选中传送门时的当前样式和封面（全相同才是 Some）。
    pub portal_look: Option<String>,
    pub portal_cover: Value,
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
        self.serial = self.serial.wrapping_add(1);
        self.selected.clone_from(selected);
        // 只看选中的几张（按 id 二分），框不框读白板缓存，不扫全部实例。
        let picked: Vec<_> = selected.iter().filter_map(|&id| snap.instance(id)).collect();
        if picked.is_empty() {
            let portals: Vec<_> = selected.iter().filter_map(|id| snap.components.get(id).filter(|c| c.kind == kb_domain::portal::KIND)).collect();
            if !portals.is_empty() && portals.len() == selected.len() {
                self.targets = portals.iter().map(|c| c.id).collect();
                self.styles.clear();
                self.mode = Mode::Portal;
                let parsed: Vec<kb_domain::portal::Portal> = portals.iter().filter_map(|c| serde_json::from_str(&c.data).ok()).collect();
                self.portal_look = same(parsed.iter().map(|p| p.look.clone()));
                self.portal_cover = same(parsed.iter().map(|p| p.cover.clone()));
                self.single = (portals.len() == 1).then(|| portals[0].id);
                return moved;
            }
        }
        self.portal_look = None;
        self.portal_cover = None;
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
        // 标题装饰读最后用的那个（没写的取功能、全局的默认：概念卡是色带、笔记是荧光笔），钮上才标得出当前那一枚。
        self.heading = same(picked.iter().zip(&patches).map(|(i, p)| {
            let kind = snap.nodes.get(&i.node).map_or("note", |n| n.kind.as_str());
            theme.look(Lod::Card, kind, &[], Some(p), None, &[]).heading.map(String::from)
        }));
        self.hl_tint = pick(|p| &p.hl_tint);
        // 皮肤装饰：优先读实例样式覆盖，没写时回退到节点 kind 的默认皮肤（如历史 quote / code / todo 卡），统一把 "card" 归一为 None。
        self.skin = same(picked.iter().zip(&patches).map(|(i, p)| {
            let raw = p.skin.as_deref().or_else(|| snap.nodes.get(&i.node).and_then(|n| theme.kind.get(&n.kind)).map(|k| k.skin.as_str()));
            let name = raw.map(|s| theme.skin_alias.get(s).map_or(s, String::as_str)).unwrap_or("card");
            (name != "card").then(|| name.to_string())
        }));
        self.text = pick(|p| &p.text);
        self.frame = pick(|p| &p.frame);
        self.cover = pick(|p| &p.cover);
        self.locked = !picked.is_empty() && picked.iter().all(|i| prop::flag(snap, i.node, prop::LOCKED));
        self.flash = !picked.is_empty() && picked.iter().all(|i| snap.nodes.get(&i.node).is_some_and(|n| deck::mark(snap, n) == Some(deck::Mark::Card)));
        self.single = (picked.len() == 1).then(|| picked[0].id);
        let parents: Vec<_> = picked.iter().map(|i| i.parent).collect();
        self.overlaps = picked.iter().filter_map(|i| board.index().rect(i.id)).any(|r| {
            board.index().cards().any(|(o, or)| !selected.contains(&o) && parents.contains(&snap.instance(o).and_then(|x| x.parent)) && kb_scene::draw::overlaps(r, or, 0.0))
        });
        moved
    }
}
