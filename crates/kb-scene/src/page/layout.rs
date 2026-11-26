//! 编辑页的几何（规则，不画）：纸放在屏幕哪儿（`paper`，铺满 / 一半——整个程序只有这一处知道页在屏幕上的位置，换版面只改它），
//! 和纸上的版心（`column`，只看纸宽，不管纸在哪）。数值全在主题 [ui.page]，逻辑像素乘 dpr 成屏幕像素。

use kb_theme::PageRule;

use crate::draw::Rect;

/// 纸的屏幕矩形：area 是白板露出来的那块（屏幕像素）。铺满：四边留 gutter（窗口宽到 wide 起换 gutter_wide）；
/// 一半：右半边，离中线 half_gap、离上右边 half_edge。下边都出画面一个 gutter（长纸往下翻）。
pub fn paper(r: &PageRule, area: Rect, half: bool, dpr: f32) -> Rect {
    let g = if area[2] / dpr >= r.wide { r.gutter_wide } else { r.gutter } * dpr;
    if half {
        let mid = (area[0] + area[2]) / 2.0;
        [mid + r.half_gap * dpr, area[1] + r.half_edge * dpr, area[2] - r.half_edge * dpr, area[3] + g]
    } else {
        [area[0] + g, area[1] + g, area[2] - g, area[3] + g]
    }
}

/// 版心离纸左边多远、多宽（屏幕像素）。铺满：宽 min(col, 纸宽 × col_share)，左边距 max(col_left, 纸宽 × col_left_share)；
/// 一半：左边距 half_left，右边留 margin_note + note_gap 给页边批注。
pub fn column(r: &PageRule, paper_w: f32, half: bool, dpr: f32) -> (f32, f32) {
    let w = paper_w / dpr;
    let (left, width) = if half {
        (r.half_left, w - r.half_left - r.margin_note - r.note_gap)
    } else {
        (r.col_left.max(w * r.col_left_share), r.col.min(w * r.col_share))
    };
    (left * dpr, width.max(0.0) * dpr)
}
