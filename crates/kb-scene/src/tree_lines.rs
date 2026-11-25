//! 树状图的父子线（design/space.md 规则 5）：从父卡右边的连接点出发，拐弯接到子卡左边，干净的细墨线（不抖、没有箭头）。
//! 颜色按父节点所在的层取墨色几档（[edge] tree_colors）。两头都是这一帧画出来的矩形才画；只在树状图里调用。

use std::collections::HashMap;

use kb_domain::{Id, Snapshot};
use kb_theme::Edges;

use crate::{
    draw::Prim,
    edge::{End, rounded},
    route,
    space::Spaces,
};

/// `members`：树状图里的实例（临时位置的键）；`drawn`：这一帧每个实例画在哪（`Spaces.items` 下标）。
#[allow(clippy::too_many_arguments)]
pub fn paint(out: &mut Vec<Prim>, snap: &Snapshot, sp: &Spaces, drawn: &[Option<End>], members: &HashMap<Id, [f64; 2]>, edge: &Edges, zoom: f32, dpr: f32) {
    let (gap, stub, corner) = (edge.tree_gap * zoom * dpr, edge.stub * zoom * dpr, edge.corner * zoom * dpr);
    for id in members.keys() {
        let Some(&k) = sp.at.get(id) else { continue };
        let Some(parent) = snap.instances[sp.items[k].inst].parent.filter(|p| members.contains_key(p)) else { continue };
        let Some(&p) = sp.at.get(&parent) else { continue };
        let (Some(a), Some(b)) = (&drawn[p], &drawn[k]) else { continue };
        // 父节点自己还有父节点在图里 = 第二层往下，换更淡的一档。
        let depth = usize::from(snap.instances[sp.items[p].inst].parent.is_some_and(|g| members.contains_key(&g)));
        let [r, g, bl, al] = edge.tree_colors[depth.min(edge.tree_colors.len() - 1)].0;
        let points = route::across(a.rect, b.rect, stub, gap);
        out.push(Prim::Line { points: rounded(&points, corner).flatten(dpr), color: [r, g, bl, al * a.opacity.min(b.opacity)], width: edge.tree_width * dpr });
    }
}
