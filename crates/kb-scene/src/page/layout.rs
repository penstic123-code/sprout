//! 编辑页的几何（规则，不画）：纸放在屏幕哪儿（`paper`——整个程序只有这一处知道页在屏幕上的位置，换版面只改它），
//! 和纸上的版心（`column`，只看纸宽，不管纸在哪）。数值全在主题 [ui.page]，逻辑像素乘 dpr 成屏幕像素。
//! 编辑页是沉浸的（纸居中、定宽）；一半只留给阅读页（S7 用同一个外壳）；聚焦看的卡放哪归 kb-app focus_view.rs，版心左右留 [ui.focus] pad。

use kb_theme::{PageRule, Theme};

use super::Mode;
use crate::draw::Rect;

/// 纸的屏幕矩形：win 是窗口（屏幕像素）。沉浸：宽 paper_w（窗口窄时两边至少留 side）、水平居中，顶离窗口 paper_top，下边出画面 past（长纸往下翻）。
/// 一半：右半边，离中线 half_gap、离上右边 half_edge，下边同样出画面。
pub fn paper(r: &PageRule, win: [f32; 2], half: bool, dpr: f32) -> Rect {
    let [w, h] = win;
    let bottom = h + r.past * dpr;
    if half {
        let mid = w / 2.0;
        return [mid + r.half_gap * dpr, r.half_edge * dpr, w - r.half_edge * dpr, bottom];
    }
    let width = (r.paper_w * dpr).min(w - 2.0 * r.side * dpr).max(0.0);
    let x = (w - width) / 2.0;
    [x, r.paper_top * dpr, x + width, bottom]
}

/// 版心离纸左边多远、多宽（屏幕像素）。沉浸：左右各留 pad[0]；一半：左边距 half_left，右边留 margin_note + note_gap 给页边批注；聚焦看左右各留 [ui.focus] pad[0]。
pub fn column(theme: &Theme, paper_w: f32, mode: Mode, dpr: f32) -> (f32, f32) {
    let (r, w) = (&theme.ui.page, paper_w / dpr);
    let (left, width) = match mode {
        Mode::Full => (r.pad[0], w - 2.0 * r.pad[0]),
        Mode::Half => (r.half_left, w - r.half_left - r.margin_note - r.note_gap),
        Mode::Focus => (theme.ui.focus.pad[0], w - 2.0 * theme.ui.focus.pad[0]),
    };
    (left * dpr, width.max(0.0) * dpr)
}
