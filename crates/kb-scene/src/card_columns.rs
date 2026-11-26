//! 卡列（瀑布流）的纯排法：给出左边、可用宽、列宽、列距、卡距、最多几列和每张卡的高，算出每张卡的矩形和总高。
//! 每张卡进当前最矮的那一列（同高取左边的），所以卡按给的顺序从左上往下铺、各列底部差不多齐。
//! 数都由调用方从主题里取来（收集盒页 `[ui.inbox_cols]`），这里不写任何尺寸。

use crate::draw::Rect;

/// 列的参数（物理像素）：列宽、列距、同一列里卡和卡的间距、最多几列。
#[derive(Clone, Copy, Debug)]
pub struct Spec {
    pub col: f32,
    pub gap: f32,
    pub row_gap: f32,
    pub max: usize,
}

/// 排好的卡列：每张卡的矩形（按给的顺序）和整块的高（最高那一列的底到 top）。
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Columns {
    pub rects: Vec<Rect>,
    pub height: f32,
}

/// 可用宽 width 里放几列、每列多宽：列数取最接近"按列宽排得下几列"的整数（至少 1、至多 max），各列再均分铺满 width，
/// 所以列宽在 col 上下浮动、左右不留一条空。卡高要按列宽算（字换行），所以调用方先问这个，再量卡高，再调 `columns`。
pub fn fit(width: f32, s: Spec) -> (usize, f32) {
    let n = (((width + s.gap) / (s.col + s.gap)).round() as usize).clamp(1, s.max.max(1));
    (n, ((width - s.gap * (n - 1) as f32) / n as f32).max(0.0))
}

/// 从 (left, top) 起排 heights 这些卡。
pub fn columns(left: f32, top: f32, width: f32, s: Spec, heights: &[f32]) -> Columns {
    let (n, w) = fit(width, s);
    // 每列下一张卡的顶。
    let mut bottoms = vec![top; n];
    let rects = heights
        .iter()
        .map(|h| {
            let c = (0..n).min_by(|a, b| bottoms[*a].total_cmp(&bottoms[*b])).unwrap_or(0);
            let x = left + c as f32 * (w + s.gap);
            let r = [x, bottoms[c], x + w, bottoms[c] + h];
            bottoms[c] = r[3] + s.row_gap;
            r
        })
        .collect();
    // 每列最后多加的一个卡距不算进总高。
    let height = bottoms.iter().map(|b| b - top).fold(0.0_f32, f32::max);
    Columns { rects, height: (height - if heights.is_empty() { 0.0 } else { s.row_gap }).max(0.0) }
}
