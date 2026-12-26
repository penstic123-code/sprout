//! 自建页面的摆放：唯一的函数 `places`，输入白板露出来的那块、主题、页面的格子设置、内容多高、滚到哪，输出页底、顶行、
//! 页面坐标 → 屏幕的换算（固定比例、竖着滚）和页底那一行（物理像素）。数全在主题 `[ui.user_page*]`；主人改布局只改这里。
//! 比例 = 露出来那块的宽（去掉页边距）÷ 页面整宽，最多 `[ui.user_page] scale` 个逻辑像素一单位（宽窗口不再放大，居中）。

use kb_scene::draw::Rect;
use kb_theme::Theme;

pub struct Places {
    /// 页面一个单位是几个物理像素。
    pub k: f32,
    /// 页面坐标 (0, 0) 在屏幕上的位置（已减去滚动）。
    pub origin: [f32; 2],
    /// 每块四周各让出多少物理像素（块之间的空的一半）。
    pub inset: f32,
    /// 顶行：大字（日期或页名）一行。
    pub head: Rect,
    /// 页底那一行（宽 = 页面宽）。
    pub row: Rect,
    /// 最多能往下滚多少物理像素。
    pub max_scroll: f32,
}

impl Places {
    /// 页面坐标的一块 [x0, y0, x1, y1] → 屏幕上画纸的矩形（已让出块间空）。
    pub fn block(&self, r: [f64; 4]) -> Rect {
        let at = |x: f64, y: f64| [self.origin[0] + x as f32 * self.k, self.origin[1] + y as f32 * self.k];
        let (a, b) = (at(r[0], r[1]), at(r[2], r[3]));
        [a[0] + self.inset, a[1] + self.inset, b[0] - self.inset, b[1] - self.inset]
    }

    /// 屏幕点 → 页面坐标（`block` 的反向，不含块间空）。
    pub fn page(&self, q: [f32; 2]) -> [f64; 2] {
        [f64::from((q[0] - self.origin[0]) / self.k), f64::from((q[1] - self.origin[1]) / self.k)]
    }
}

/// area：白板露出来的那块；width：页面整宽（页面单位，`[page] width`）；content：块的最下沿（页面单位）；scroll：往下滚了多少物理像素。
pub fn places(theme: &Theme, area: Rect, dpr: f32, width: f64, content: f64, scroll: f32) -> Places {
    let (page, row) = (theme.ui_style("user_page", &[]), theme.ui_style("user_page_row", &[]));
    let m = page.padding * dpr;
    let k = ((area[2] - area[0] - 2.0 * m) / width as f32).min(page.scale * dpr).max(0.0);
    let w = width as f32 * k;
    let x0 = (area[0] + area[2] - w) / 2.0;
    let top = area[1] + m / 2.0;
    // 顶行、页底那一行和块的纸边对齐：左右各让出块间空的一半。
    let inset = page.band * k / 2.0;
    let head = [x0 + inset, top - scroll, x0 + w - inset, top - scroll + page.size[1] * dpr];
    let origin = [x0, head[3]];
    let row_top = origin[1] + content as f32 * k + row.padding * dpr;
    let row_r = [x0 + inset, row_top, x0 + w - inset, row_top + row.size[1] * dpr];
    // 整页多高（不滚时）：页底那一行再留一个页边距。
    let bottom = row_r[3] + scroll + m;
    Places { k, origin, inset, head, row: row_r, max_scroll: (bottom - area[3]).max(0.0) }
}

/// 一行钮（字，带不带 ＋ 图标）：right = false 从 x 起往右排，true 排到右边贴着 x；每颗宽 = 字宽 + 两边 padding + 半个 padding 的余量（量字和排字差一点点也不截掉最后一个字；有图标再加图标和半个 padding）。
pub fn flow(theme: &Theme, measure: &mut dyn kb_ui::Measure, row: Rect, x: f32, labels: &[(&str, bool)], right: bool, dpr: f32) -> Vec<Rect> {
    let (b, gap) = (theme.ui_style("button", &[]), theme.ui_style("user_page_row", &[]).size[0] * dpr);
    let icon = theme.ui.parts.get("icon").and_then(|p| p.size).map_or(0.0, |s| s[0] * dpr);
    let (h, pad, t) = (b.size[1] * dpr, b.padding * dpr, &b.title);
    let y = (row[1] + row[3] - h) / 2.0;
    let widths: Vec<f32> = labels.iter().map(|(l, with_icon)| measure.width(l, kb_ui::font_of(t, &theme.global.font), t.size, t.weight, t.tracking) * dpr + pad * 2.5 + if *with_icon { icon + pad / 2.0 } else { 0.0 }).collect();
    let total = widths.iter().sum::<f32>() + gap * widths.len().saturating_sub(1) as f32;
    let mut at = if right { x - total } else { x };
    widths
        .iter()
        .map(|w| {
            let r = [at, y, at + w, y + h];
            at += w + gap;
            r
        })
        .collect()
}
