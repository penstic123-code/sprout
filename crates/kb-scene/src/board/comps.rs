//! 组件这一遍（进度、视图、关系白板……）：和卡片画在同一层，样子来自主题 [component.<kind>]。
//! 只画当前空间和展开的框（任意层）里的，各按自己的 parent 换算到当前空间；画的同时报出点得到的地方。

use super::Cx;
use crate::{
    components::{BuildCx, Hit},
    draw::{Prim, Rect, overlaps},
    space::Shown,
};

pub fn paint(cx: &Cx, shown: &Shown, out: &mut Vec<Prim>, pills: &mut Vec<(Rect, Hit)>) {
    let (sp, snap, theme, ui, dpr) = (cx.sp, cx.snap, cx.theme, cx.ui, cx.dpr);
    pills.clear();
    for c in shown.spaces().flat_map(|s| &sp.spaces[s].components) {
        let (Some(place), Some(comp)) = (shown.place(c.parent), snap.components.get(&c.id)) else { continue };
        let (pos, k) = (place.map(comp.pos), cx.zoom as f32 * dpr * place.scale() as f32);
        let [w, h] = c.size.map(|v| v * k / 2.0);
        let at = cx.view.to_screen(pos).map(|v| v as f32);
        let rect = [at[0] - w, at[1] - h, at[0] + w, at[1] + h];
        if overlaps(rect, cx.screen, 0.0) {
            let feed = ui.views.and_then(|f| f.get(&c.id)).map(|f| &**f);
            let bx = BuildCx { theme, rect, k, dpr, seed: c.id.seed(), id: c.id, feed, lift: ui.lift, grip: false, leave: &[], pointer: ui.cursor, reserve: 0.0 };
            c.comp.paint(&bx, out, pills);
        }
    }
}
