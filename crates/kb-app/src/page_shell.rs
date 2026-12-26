//! 阅读 / 复习页顶栏和画笔条共用的摆位函数（design/ui-redesign.md「编辑页规矩」）：
//! 左上返回钮（`back`）、状态行位置（`foot`）、画笔工具条位置（`pen`，page_pen.rs）；数全在主题 [ui.page]。

use kb_scene::draw::Rect;
use kb_theme::Theme;

/// 左上的返回钮（圆钮 [ui.round_button]）：离窗口左、上 bar。
pub fn back(theme: &Theme, d: f32) -> Rect {
    let (r, [w, h]) = (&theme.ui.page, theme.ui_style("round_button", &[]).size.map(|v| v * d));
    let (x, y) = (r.bar[0] * d, r.bar[1] * d);
    [x, y, x + w, y + h]
}

/// 纸底的状态行：左右对齐纸上的版心（纸的矩形 paper 去掉 pad[0]），底离窗口底 foot，高取 [ui.page_status]。
pub fn foot(theme: &Theme, paper: Rect, win: [f32; 2], d: f32) -> Rect {
    let (r, h) = (&theme.ui.page, theme.ui_style("page_status", &[]).size[1] * d);
    let bottom = win[1] - r.foot * d;
    [paper[0] + r.pad[0] * d, bottom - h, paper[2] - r.pad[0] * d, bottom]
}

/// 页上的画笔条（大小 size）：纸下居中，坐在状态行上面、隔 [ui.page_pen] padding；再挪拖开的位移 offset，整条留在窗口里。
pub fn pen(theme: &Theme, paper: Rect, win: [f32; 2], size: [f32; 2], offset: [f32; 2], d: f32) -> Rect {
    let row = foot(theme, paper, win, d);
    let gap = theme.ui_style("page_pen", &[]).padding * d;
    let x = ((paper[0] + paper[2] - size[0]) / 2.0 + offset[0]).clamp(0.0, (win[0] - size[0]).max(0.0));
    let y = (row[1] - gap - size[1] + offset[1]).clamp(0.0, (win[1] - size[1]).max(0.0));
    [x, y, x + size[0], y + size[1]]
}
