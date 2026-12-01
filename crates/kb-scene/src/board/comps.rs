//! 组件这一遍（进度、视图、关系白板……）：样子来自主题 [component.<kind>]。
//! 只画当前空间和展开的框（任意层）里的，各按自己的 parent 换算到当前空间；画的同时报出点得到的地方。
//! 层次（design/map.md R5）：组件和卡排在同一个 (z, id) 序里，所以先单独画出来，再按序插进卡的图元中间；
//! 报出每个组件盖住的矩形和它前面有几张卡（`Over`），点中的顺序据此和画的一致（hit.rs、hits.rs）。

use std::cmp::Ordering;

use kb_domain::layer_cmp;

use super::{Cx, cards::Laid};
use crate::{
    components::{BuildCx, Hit},
    draw::{Prim, Rect, overlaps},
    space::Shown,
};

/// 组件在画序里的位置：给命中用。
#[derive(Default)]
pub struct Over {
    /// （组件 id，屏幕矩形，画它之前画了几张卡）。
    pub covers: Vec<(kb_domain::Id, Rect, usize)>,
    /// 每个组件在 `pills` 里的段：（段尾下标，画它之前画了几张卡），按 pills 的顺序。
    pub spans: Vec<(usize, usize)>,
}

pub fn paint(cx: &Cx, shown: &Shown, laid: &Laid, items: &mut Vec<Prim>, pills: &mut Vec<(Rect, Hit)>, over: &mut Over) {
    let (sp, snap, theme, ui, dpr) = (cx.sp, cx.snap, cx.theme, cx.ui, cx.dpr);
    pills.clear();
    over.covers.clear();
    over.spans.clear();
    let mut comps: Vec<_> = shown.spaces().flat_map(|s| &sp.spaces[s].components).filter_map(|c| Some((c, snap.components.get(&c.id)?, shown.place(c.parent)?))).collect();
    comps.sort_unstable_by(|a, b| layer_cmp(a.1.layer(), b.1.layer()));
    let cards = laid.cards();
    let layer = |id: &kb_domain::Id| snap.instances[sp.items[sp.at[id]].inst].layer();
    let mut put = Vec::new();
    for (c, comp, place) in comps {
        // 拖动中的组件按预览位置画（和卡同一份 `ui.drag`：当前空间里的世界位移）。
        let d = ui.drag.filter(|(ids, _)| ids.contains(&c.id)).map_or([0.0, 0.0], |(_, d)| d);
        let at_pos = place.map(comp.pos);
        let (pos, k) = ([at_pos[0] + d[0], at_pos[1] + d[1]], cx.zoom as f32 * dpr * place.scale() as f32);
        let [w, h] = c.size.map(|v| v * k / 2.0);
        let at = cx.view.to_screen(pos).map(|v| v as f32);
        let rect = [at[0] - w, at[1] - h, at[0] + w, at[1] + h];
        if !overlaps(rect, cx.screen, 0.0) {
            continue;
        }
        let rank = cards.partition_point(|(id, _)| layer_cmp(layer(id), comp.layer()) == Ordering::Less);
        let feed = ui.views.and_then(|f| f.get(&c.id)).map(|f| &**f);
        let bx = BuildCx { theme, rect, k, dpr, seed: c.id.seed(), id: c.id, snap: Some(snap), feed, lift: ui.lift, grip: false, leave: &[], pointer: ui.cursor, reserve: 0.0 };
        let mut out = Vec::new();
        c.comp.paint(&bx, &mut out, pills);
        over.covers.push((c.id, rect, rank));
        over.spans.push((pills.len(), rank));
        put.push((laid.start.get(rank).copied().unwrap_or(items.len()), out));
    }
    // 从后往前插：前面的位置不受影响，同一处的几个组件保持 (z, id) 序。
    for (at, out) in put.into_iter().rev() {
        items.splice(at..at, out);
    }
}
