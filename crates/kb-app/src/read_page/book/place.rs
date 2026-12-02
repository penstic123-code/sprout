//! 书页的几何：书占的那块、每页没滚动时的屏幕矩形、页面坐标和屏幕坐标互转（纯函数，不碰状态）。

use kb_scene::draw::Rect;
use kb_theme::ReadRule;

/// 书占的那块（屏幕像素）：按可调分屏比例 `split`（0.26..=1.0）。
#[cfg(feature = "shots")] // 只有截图用
pub fn column(r: &ReadRule, win: [f32; 2], full: bool) -> Rect {
    [0.0, 0.0, if full { win[0] } else { win[0] * r.split }, win[1]]
}

/// 分屏比例的下限；拖到 `FULL_AT` 以上就算铺满（行为默认值，不进主题）。
pub(super) const SPLIT_MIN: f32 = 0.26;
pub(super) const FULL_AT: f32 = 0.985;

pub(super) fn column_split(win: [f32; 2], split: f32) -> Rect {
    [0.0, 0.0, win[0] * split.clamp(SPLIT_MIN, 1.0), win[1]]
}

/// 这一帧书区的几何：书占的那块、每页滚动后的屏幕矩形、看得见的页、页尺寸、顶栏热区高。
pub(super) struct Lay<'a> {
    pub area: Rect,
    pub shown: Vec<Rect>,
    pub visible: Vec<u32>,
    pub sizes: &'a [[f32; 2]],
    pub top_bar_h: f32,
}

impl Lay<'_> {
    /// p 落在哪一页（只看看得见的页）。
    pub fn page_at(&self, p: [f32; 2]) -> Option<u32> {
        self.visible.iter().copied().find(|&k| kb_ui::geom::contains(self.shown[k as usize], p))
    }
}

/// 每页没滚动时的屏幕矩形。sizes：每页尺寸（点）。
pub fn pages(r: &ReadRule, area: Rect, sizes: &[[f32; 2]], full: bool, d: f32) -> Vec<Rect> {
    let base = if full { r.fill_w } else { r.page_w };
    let width = (base * d).min((area[2] - area[0] - 2.0 * r.side * d).max(160.0 * d));
    let x = (area[0] + area[2] - width) / 2.0;
    let mut y = r.top * d;
    sizes
        .iter()
        .map(|s| {
            let h = width * s[1] / s[0];
            let rect = [x, y, x + width, y + h];
            y += h + r.page_gap * d;
            rect
        })
        .collect()
}

/// 页面坐标 → 屏幕：rc 是这页纸的屏幕矩形，size 是页尺寸（点）。
pub fn to_screen(rc: Rect, size: [f32; 2], p: [f32; 2]) -> [f32; 2] {
    let s = (rc[2] - rc[0]) / size[0];
    [rc[0] + p[0] * s, rc[1] + (size[1] - p[1]) * s]
}

pub(super) fn to_page(rc: Rect, size: [f32; 2], q: [f32; 2]) -> [f32; 2] {
    let s = (rc[2] - rc[0]) / size[0];
    [(q[0] - rc[0]) / s, size[1] - (q[1] - rc[1]) / s]
}

/// 页面上的矩形 [左, 下, 宽, 高] → 屏幕矩形。
pub(super) fn rect_on(rc: Rect, size: [f32; 2], r: [f32; 4]) -> Rect {
    let [x0, y0] = to_screen(rc, size, [r[0], r[1] + r[3]]);
    let [x1, y1] = to_screen(rc, size, [r[0] + r[2], r[1]]);
    [x0, y0, x1, y1]
}
