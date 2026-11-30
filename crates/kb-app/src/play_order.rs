//! 播放的顺序（规则，不画东西；画在 play_view.rs）：一块白板或一个框里直接放着的东西，按读的顺序排——
//! 从上到下一行一行，行里从左到右。中心的上下差在 `[ui.play] row` 以内算同一行（卡高矮不一，中心不会正好对齐）。
//! 为什么按位置不按连线：主人摆卡本身就是在排顺序，屏幕上看到的先后和播放的先后一致；连线常常成环、分叉、也可能一条没有。
//! 根空间（frame = None）同样只看位置，区域不分组（协调者 2026-11-27 先这样定，ui-redesign.md「白板编辑规矩」播放）。
//! 里面还装着东西的（子框、文件夹卡）当一张卡排进来，播到它时可以走进去接着播它里面的（play_view.rs）。

use std::collections::HashSet;

use kb_domain::{Id, Snapshot};

/// 播放里的一张。inner：它里面还放着东西，可以走进去。
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Card {
    pub inst: Id,
    pub node: Id,
    pub inner: bool,
}

/// frame（框的实例；None = 根空间）里直接放着的东西，按读的顺序。
pub fn cards(snap: &Snapshot, frame: Option<Id>, row: f64) -> Vec<Card> {
    let inside: Vec<_> = snap.instances.iter().filter(|i| i.parent == frame).collect();
    // 哪些实例里面还放着东西：扫一遍记下来，不每张卡都扫全部实例。
    let parents: HashSet<Id> = snap.instances.iter().filter_map(|i| i.parent).collect();
    let mut order: Vec<_> = inside.iter().map(|i| (i.pos, i)).collect();
    reading_order(&mut order, row);
    order.iter().map(|(_, i)| Card { inst: i.id, node: i.node, inner: parents.contains(&i.id) }).collect()
}

/// 把（中心位置, 东西）排成读的顺序；目录视图的卡（board_list/data.rs）也按它排。
pub fn reading_order<T>(order: &mut [([f64; 2], T)], row: f64) {
    order.sort_by(|a, b| a.0[1].total_cmp(&b.0[1]));
    // 一行从最上面那张开始，中心低出 row 以内的都归这一行；行里按左右排。
    let mut start = 0;
    while start < order.len() {
        let top = order[start].0[1];
        let end = start + order[start..].iter().take_while(|(p, _)| p[1] - top <= row).count();
        order[start..end].sort_by(|a, b| a.0[0].total_cmp(&b.0[0]));
        start = end;
    }
}
