//! 选字：纯函数，字框表 + 指针位置进，字的下标区间、行矩形、文字出（design/reading.md 第 7 节）。
//! 位置都是页面坐标（点）；屏幕到页面的换算归调用方。框宽高为 0 的字（PDFium 补的换行、空格）不参与命中，
//! 但落在选中区间里时照样算进文字。

use std::ops::Range;

use crate::text::TextLayer;

/// 按下的点 `p` 落在哪个字上（字框四周放宽 `slop` 点），落在空白处返回 None——阅读页据此分"选字"还是"框区域"。
pub fn hit(layer: &TextLayer, p: [f32; 2], slop: f32) -> Option<usize> {
    solid(layer).filter(|&(_, r)| dist(r, p) <= slop).min_by(|a, b| dist(a.1, p).total_cmp(&dist(b.1, p))).map(|(i, _)| i)
}

/// 从 `a` 拖到 `b` 选中的字（阅读顺序的下标区间，左闭右开）。两头各取离点最近的字，点在字的左半边就从字前面断开，
/// 右半边从后面断开，所以拖过半个字才算选上它。什么都没选上返回 None。
pub fn span(layer: &TextLayer, a: [f32; 2], b: [f32; 2]) -> Option<Range<usize>> {
    let (x, y) = (caret(layer, a)?, caret(layer, b)?);
    (x != y).then(|| x.min(y)..x.max(y))
}

/// 区间里的字按行并成矩形 `[左, 下, 宽, 高]`：画选区、画摘录标记、存进 `source.rects` 都用它。
/// 下一个字的竖直中心不在当前矩形的上下范围里就另起一行。
pub fn rects(layer: &TextLayer, range: Range<usize>) -> Vec<[f32; 4]> {
    let mut out: Vec<[f32; 4]> = Vec::new();
    for c in &layer.chars[range] {
        let r = c.rect;
        if r[2] <= 0.0 || r[3] <= 0.0 {
            continue;
        }
        let mid = r[1] + r[3] / 2.0;
        match out.last_mut() {
            Some(l) if mid >= l[1] && mid <= l[1] + l[3] => {
                let (x0, y0) = (l[0].min(r[0]), l[1].min(r[1]));
                let (x1, y1) = ((l[0] + l[2]).max(r[0] + r[2]), (l[1] + l[3]).max(r[1] + r[3]));
                *l = [x0, y0, x1 - x0, y1 - y0];
            }
            _ => out.push(r),
        }
    }
    out
}

/// 区间里的文字。PDFium 的换行是 `\r\n`，这里只留 `\n`，和 Markdown 一致。
pub fn quote(layer: &TextLayer, range: Range<usize>) -> String {
    layer.chars[range].iter().map(|c| c.ch).filter(|&c| c != '\r').collect()
}

/// 点 `p` 处的断点：离它最近的字之前（点在字的左半边）或之后。
fn caret(layer: &TextLayer, p: [f32; 2]) -> Option<usize> {
    let (i, r) = solid(layer).min_by(|a, b| dist(a.1, p).total_cmp(&dist(b.1, p)))?;
    Some(if p[0] < r[0] + r[2] / 2.0 { i } else { i + 1 })
}

/// 有面积的字（下标、框）。
fn solid(layer: &TextLayer) -> impl Iterator<Item = (usize, [f32; 4])> + '_ {
    layer.chars.iter().enumerate().map(|(i, c)| (i, c.rect)).filter(|(_, r)| r[2] > 0.0 && r[3] > 0.0)
}

/// 点到矩形的距离，在里面为 0。
fn dist(r: [f32; 4], p: [f32; 2]) -> f32 {
    let dx = (r[0] - p[0]).max(p[0] - (r[0] + r[2])).max(0.0);
    let dy = (r[1] - p[1]).max(p[1] - (r[1] + r[3])).max(0.0);
    dx.hypot(dy)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::text::Char;

    /// 两行字："ab" 在上（y 100..110），PDFium 补的换行，"cd" 在下（y 80..90）；每个字宽 10。
    fn layer() -> TextLayer {
        let c = |ch, x, y| Char { ch, rect: [x, y, 10.0, 10.0] };
        let nl = |ch| Char { ch, rect: [0.0; 4] };
        TextLayer { chars: vec![c('a', 0.0, 100.0), c('b', 10.0, 100.0), nl('\r'), nl('\n'), c('c', 0.0, 80.0), c('d', 10.0, 80.0)] }
    }

    #[test]
    fn drag_across_lines_selects_in_reading_order() {
        let l = layer();
        assert_eq!(hit(&l, [5.0, 105.0], 0.0), Some(0));
        assert_eq!(hit(&l, [50.0, 50.0], 2.0), None);
        // 从 b 的右半边拖到 c 的右半边：选中换行和 c；倒着拖结果一样
        let s = span(&l, [17.0, 105.0], [7.0, 85.0]).unwrap();
        assert_eq!(s, 2..5);
        assert_eq!(span(&l, [7.0, 85.0], [17.0, 105.0]), Some(2..5));
        assert_eq!(quote(&l, s.clone()), "\nc");
        assert_eq!(rects(&l, 0..6), vec![[0.0, 100.0, 20.0, 10.0], [0.0, 80.0, 20.0, 10.0]]);
        // 没拖过半个字：什么都没选
        assert_eq!(span(&l, [1.0, 105.0], [3.0, 105.0]), None);
    }
}
