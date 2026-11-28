//! 目标样式的缓存：一万个实例只有几十种（类型、覆盖、树配色、状态、界面状态）组合，合并只做几十次
//! （review/2026-11-24-p1p2.md 条 29）。白板每帧只给画出来的实例合并（数量受两层限制），后台备纸形时也走这一条规则。
//! 缓存自己拥有结果（皮肤复制一份），不借主题：白板把它跨帧留着，主题或后台缓存换了才清（`Board` 管什么时候清）。

use std::collections::HashMap;

use kb_domain::{Id, Instance, Node};
use kb_theme::{Frame, Lod, NodePatch, NodeStyle, Rgba, Skin, Theme};

use crate::basis::Basis;

/// 类型以外的键：（级别、有覆盖的区域、挑了色的框、树配色的号、有覆盖的实例、状态、三种界面状态的位）。
/// 级别在键里：同一帧里当前空间和展开的框里的卡可能不在同一级。
type Rest = (Lod, Option<Id>, Option<Id>, Option<u32>, Option<Id>, &'static str, u8);

/// 类型在外层：按 `&str` 查，不必每次分配一个 String 当键。值带一个按出现先后编的号。
#[derive(Default)]
pub struct Looks {
    by_kind: HashMap<String, HashMap<Rest, (NodeStyle, Skin, u32)>>,
    count: u32,
    /// 框的样子（Theme::frame_for）：没有覆盖的框共用一份（键 None），有覆盖的按实例。
    frames: HashMap<Option<Id>, Frame>,
    /// 浮条预览中的覆盖（实例 id → 整份覆盖，盖在快照里的覆盖之上）；换了预览由白板清缓存、换这一份。
    pub preview: HashMap<Id, NodePatch>,
}

/// 三种界面状态，顺序和键里的位一致。
const STATES: [&str; 3] = ["hover", "selected", "faded"];

impl Looks {
    /// 一个缓存只在一个主题、一份派生数据（basis）下用；换了就清空。
    pub fn clear(&mut self) {
        self.by_kind.clear();
        self.count = 0;
        self.frames.clear();
    }

    /// 浮条悬停预览状态变化时只清预览目标的临时缓存（或旁路），不无故清空全白板 `Looks` 与封面缓存。
    pub fn has_preview(&self, inst: Id) -> bool {
        self.preview.contains_key(&inst)
    }

    /// 枢纽卡 inst 展开成框、收起成目录卡时框的样子：[frame] → 框皮肤 → 实例覆盖（design/canvas-objects.md）。
    pub fn frame(&mut self, theme: &Theme, basis: &Basis, inst: &Instance) -> &Frame {
        let own = self.preview.get(&inst.id).or_else(|| basis.patches.get(&inst.id).and_then(Option::as_ref));
        self.frames.entry(own.map(|_| inst.id)).or_insert_with(|| theme.frame_for(own))
    }

    /// 一次取出框样式、悬停预览色板覆盖（`Some(None)` = 预览清除颜色）与荧光笔色板覆盖，避免重复查找和借用冲突。
    pub fn frame_info<'a>(&'a mut self, theme: &Theme, basis: &'a Basis, inst: &Instance) -> (&'a Frame, Option<Option<&'a str>>, Option<&'a str>) {
        let preview = self.preview.get(&inst.id);
        let own = preview.or_else(|| basis.patches.get(&inst.id).and_then(Option::as_ref));
        let frame = self.frames.entry(own.map(|_| inst.id)).or_insert_with(|| theme.frame_for(own));
        let preview_tint = preview.map(|p| p.tint.as_deref());
        let hl_tint = own.and_then(|p| p.hl_tint.as_deref());
        (frame, preview_tint, hl_tint)
    }

    /// 清除指定一组预览实例对应的缓存槽，避免悬停换项清空全板缓存。
    pub fn invalidate_preview(&mut self, ids: impl IntoIterator<Item = Id>) {
        let set: std::collections::HashSet<Id> = ids.into_iter().collect();
        if set.is_empty() {
            return;
        }
        for id in &set {
            self.frames.remove(&Some(*id));
        }
        for map in self.by_kind.values_mut() {
            map.retain(|k, _| !k.2.is_some_and(|p| set.contains(&p)) && !k.4.is_some_and(|o| set.contains(&o)));
        }
    }

    /// 悬停预览中的色板名：`None` = 当前实例无预览，`Some(None)` = 正在预览“清除颜色”，`Some(Some(t))` = 正在预览色板 `t`。
    pub fn preview_tint(&self, inst: Id) -> Option<Option<&str>> {
        self.preview.get(&inst).map(|p| p.tint.as_deref())
    }

    /// 框或卡片此刻的荧光笔色板覆盖（优先读悬停预览，再读快照实例覆盖）。
    pub fn hl_tint<'a>(&'a self, basis: &'a Basis, inst: Id) -> Option<&'a str> {
        self.preview
            .get(&inst)
            .or_else(|| basis.patches.get(&inst).and_then(Option::as_ref))
            .and_then(|p| p.hl_tint.as_deref())
    }

    /// （不等后台重建空间）。没有是 None。
    pub fn chalk(&self, theme: &Theme, basis: &Basis, inst: Id) -> Option<Rgba> {
        theme.chalk(self.preview.get(&inst).or_else(|| basis.patches.get(&inst).and_then(Option::as_ref)))
    }

    /// 实例的目标样式、皮肤和样式的号（同号同样式，裁剪缓存按号去重，不用逐个比样式）。
    /// flags：悬停、选中、淡出（顺序同 STATES）。
    pub fn get(&mut self, theme: &Theme, level: Lod, basis: &Basis, inst: &Instance, node: &Node, flags: [bool; 3]) -> (NodeStyle, &Skin, u32) {
        let region = basis.patches.get(&inst.region).and_then(Option::as_ref);
        let preview = &self.preview;
        let patch = |id: &Id| preview.get(id).or_else(|| basis.patches.get(id).and_then(Option::as_ref));
        let own = patch(&inst.id);
        let color = basis.colors.of.get(&node.id).copied();
        // 框的材质要换墨（黑板的粉笔白）时按框分开缓存：没有纸的卡（自由文字）的字换成粉笔白。
        // 卡片自身颜色独立，不随拖入 / 拖出白板而强行改染所在框的 tint。
        let chalk = inst.parent.and_then(|p| theme.chalk(patch(&p)));
        let frame = inst.parent.filter(|_| chalk.is_some());
        let bits = flags.iter().enumerate().fold(0u8, |b, (i, on)| b | (u8::from(*on) << i));
        let status = node.status.word();
        let kind = node.kind.as_str();
        if !self.by_kind.contains_key(kind) {
            self.by_kind.insert(kind.to_string(), HashMap::new());
        }
        let map = self.by_kind.get_mut(kind).expect("刚插入");
        let count = &mut self.count;
        let (style, skin, n) = map.entry((level, region.map(|_| inst.region), frame, color, own.map(|_| inst.id), status, bits)).or_insert_with(|| {
            let states: Vec<&str> = STATES.iter().zip(flags).filter(|(_, on)| *on).map(|(s, _)| *s).collect();
            // 区域在下，树配色盖在上面（仅白板本身带稳定角色色，普通卡片独立）。
            let base: Vec<&NodePatch> = region.into_iter().chain(color.map(|c| basis.colors.roles[c as usize].get(level))).collect();
            let mut look = theme.look(level, kind, &base, own, Some(status), &states);
            if let Some(c) = chalk.filter(|_| look.style.fill.0[3] <= 0.0) {
                let st = &mut look.style;
                for t in [&mut st.title, &mut st.body, &mut st.tag] {
                    t.color = c.with_alpha(t.color.0[3]);
                }
            }
            *count += 1;
            (look.style, look.skin.clone(), *count - 1)
        });
        (style.clone(), skin, *n)
    }
}
