//! 目标样式的缓存：一万个实例只有几十种（类型、覆盖、树配色、状态、界面状态）组合，合并只做几十次
//! （review/2026-11-24-p1p2.md 条 29）。白板每帧只给画出来的实例合并（数量受两层限制），后台备纸形时也走这一条规则。

use std::collections::HashMap;

use kb_domain::{Id, Instance, Node};
use kb_theme::{Lod, NodePatch, NodeStyle, Skin, Theme};

use crate::basis::Basis;

/// 键：（级别、类型、有覆盖的区域、树配色的号、有覆盖的实例、状态、三种界面状态的位）；值带一个按出现先后编的号。
/// 级别在键里：同一帧里当前空间和展开的框里的卡可能不在同一级。主题不在键里：一个缓存只在一个主题下用（一帧，或一次重建）。
pub type Looks<'t> = HashMap<(Lod, &'t str, Option<Id>, Option<u32>, Option<Id>, &'static str, u8), (NodeStyle, &'t Skin, u32)>;

/// 三种界面状态，顺序和键里的位一致。
const STATES: [&str; 3] = ["hover", "selected", "faded"];

/// 实例的目标样式、皮肤和样式的号（同号同样式，裁剪缓存按号去重，不用逐个比样式）。
/// flags：悬停、选中、淡出（顺序同 STATES）。
pub fn look<'t>(looks: &mut Looks<'t>, theme: &'t Theme, level: Lod, basis: &'t Basis, inst: &Instance, node: &'t Node, flags: [bool; 3]) -> (NodeStyle, &'t Skin, u32) {
    let region = basis.patches.get(&inst.region).and_then(Option::as_ref);
    let own = basis.patches.get(&inst.id).and_then(Option::as_ref);
    let color = basis.colors.of.get(&node.id).copied();
    let bits = flags.iter().enumerate().fold(0u8, |b, (i, on)| b | (u8::from(*on) << i));
    let status = node.status.word();
    let next = looks.len() as u32;
    *looks.entry((level, node.kind.as_str(), region.map(|_| inst.region), color, own.map(|_| inst.id), status, bits)).or_insert_with(|| {
        let states: Vec<&str> = STATES.iter().zip(flags).filter(|(_, on)| *on).map(|(s, _)| *s).collect();
        // 区域在下，树配色盖在上面（中心主题没有色板，用区域的）。
        let base: Vec<&NodePatch> = region.into_iter().chain(color.map(|c| basis.colors.roles[c as usize].get(level))).collect();
        let look = theme.look(level, &node.kind, &base, own, Some(status), &states);
        (look.style, look.skin, next)
    })
}
