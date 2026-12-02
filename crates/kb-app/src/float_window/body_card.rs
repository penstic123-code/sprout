//! 浮窗里的单张卡片对照看：后台取文档（`DocFetch`），用纸面排版（`page::paint`，`Mode::Focus`）排进窗内容区，滚轮翻页。

use kb_scene::{
    draw::{Prim, Rect},
    page::{self, Mode as PageMode, Sheet},
};
use kb_ui::geom::contains;

use super::{In, win::Content};
use crate::{page_text::PageText, page_view::Origin};

/// 排好卡片的图元进 `prims`（窗内容区局部坐标）。返回 (排好了没有, 还在后台取文档)。
pub(super) fn paint(content: &mut Content, f: &In, canvas: Rect, active: bool, picker_open: bool, page_text: &mut PageText, prims: &mut Vec<Prim>) -> (bool, bool) {
    let Content::Card { node, inst, fetch, scroll, content_h, photos } = content else { return (false, false) };
    let origin = inst.map_or(Origin::Inbox, Origin::Card);
    let _ = fetch.poll(*node, origin, f.snap, f.theme, None, f.root);
    let busy = fetch.busy();
    let Some(doc) = fetch.doc().cloned() else { return (false, busy) };
    prims.clear();
    let local: Rect = [0.0, 0.0, (canvas[2] - canvas[0]).max(1.0), (canvas[3] - canvas[1]).max(1.0)];
    let over = f.input.pointer.filter(|&p| active && contains(canvas, p) && !picker_open).map(|p| [p[0] - canvas[0], p[1] - canvas[1]]);
    let sheet = Sheet {
        rect: local,
        settled: local,
        mode: PageMode::Focus,
        scroll: *scroll,
        alpha: 1.0,
        dpr: f.dpr,
        screen_h: local[3],
        edit: None,
        folded: None,
        pointer: over,
        sounds: f.sounds,
    };
    let drawn = page::paint(prims, f.theme, &doc, &sheet, page_text, photos);
    *content_h = drawn.height;
    *scroll = scroll.min((*content_h - local[3]).max(0.0));
    (true, busy)
}

/// 滚轮翻页：滚动量乘主题步长，夹在 [0, 内容高 - 可视高]。
pub(super) fn wheel(content: &mut Content, canvas: Rect, delta_y: f64, step: f32) {
    let Content::Card { scroll, content_h, .. } = content else { return };
    let view_h = (canvas[3] - canvas[1]).max(1.0);
    let max_s = (*content_h - view_h).max(0.0);
    *scroll = (*scroll - delta_y as f32 * step).clamp(0.0, max_s);
}

