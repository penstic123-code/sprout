//! 白板卡上的页上笔迹（design/editor.md「在页上画」）：卡露出的是编辑页的开头（标题 + 正文摘录），
//! 页上画的笔迹落在这一截里的，按同一个比例缩到卡上画出来，裁在卡里；落在卡外的不画。
//!
//! 换算规则（只这一条）：页面坐标按卡宽等比缩放——编辑页版心的宽（[ui.page] 纸宽减左右 pad，page/layout.rs `column`）
//! 对上卡的字栏宽（slots.rs `text_box`），版心左边对字栏左边，页上标题顶（纸顶下 pad[1]）对字栏顶。
//! 为什么不按挂点认字：卡上的正文是压平、截断、换了字号重排的摘录，块和字在卡上的位置只有画的那一刻在 slots.rs 里才知道，
//! 要认字就得在后台按卡宽把正文再排一遍；按比例缩是一个仿射，后台只备一次点，每帧只换平移和缩放（同白板笔迹 ink/mod.rs）。
//! 所以用挂点画下时记的 `home`（页面单位）：正文后来改了、挂点搬了，卡上仍画在画下时的位置。
//! 线宽跟着比例缩，最细 [stroke] thin（ink/paint.rs 那一条）。远看（正文不显示的级别）不画。

use std::collections::HashMap;

use kb_domain::{Id, Snapshot, Stroke};
use kb_theme::Theme;

use crate::{
    draw::{Prim, Rect},
    ink::{follow, paint},
    page::{Mode, ink::{self, Placed}, layout},
    slots::Card,
};

/// 一条页上笔迹：点已加上挂点的 home（页面单位，相对版心左边、纸顶），和这些点的外接框（剔除用）。
pub struct Line {
    pub stroke: Stroke,
    pub bounds: [f64; 4],
}

/// 快照里带 `page` 的笔迹按笔记分好（basis.rs 在后台按快照版本建一次）。按 id 排（快照是有序表），画的先后稳定。
/// 跳过阅读页 PDF 批注（`At::Pdf`），避免把 PDF 页面坐标的荧光笔/画笔误画到白板上的书卡表面。
pub fn gather(snap: &Snapshot) -> HashMap<Id, Vec<Line>> {
    let mut out: HashMap<Id, Vec<Line>> = HashMap::new();
    for s in snap.strokes.values() {
        let Some(a) = s.page.as_ref() else { continue };
        if matches!(a.at, kb_domain::page_anchor::At::Pdf { .. }) {
            continue;
        }
        let [hx, hy] = a.home.map(|v| v as f64);
        let points: Vec<[f64; 3]> = s.points.iter().map(|p| [p[0] + hx, p[1] + hy, p[2]]).collect();
        let bounds = follow::bounds(&points);
        out.entry(a.note).or_default().push(Line { stroke: Stroke { points, ..s.clone() }, bounds });
    }
    out
}

/// 卡上的这一截页面里看得见的笔迹。text：卡的字栏（屏幕像素，slots.rs `text_box`）；card：卡的矩形和形状（裁在里面）。
pub fn paint(out: &mut Vec<Prim>, theme: &Theme, lines: &[Line], text: Rect, card: &Card, dpr: f32, alpha: f32) {
    let page = &theme.ui.page;
    let col = layout::column(theme, page.paper_w, Mode::Full, 1.0).1;
    if lines.is_empty() || col <= 0.0 {
        return;
    }
    // 一个页面单位在卡上多少屏幕像素；页上 (0, pad[1]) 落在字栏左上角。
    let k = (text[2] - text[0]) / col;
    let origin = [text[0], text[1] - page.pad[1] * k];
    let c = card.rect;
    let on_card = |l: &Line| {
        let half = paint::brush(theme, &l.stroke.tool).width * l.stroke.size.unwrap_or(1.0) / 2.0;
        let b = l.bounds.map(|v| v as f32);
        let lo = [origin[0] + (b[0] - half) * k, origin[1] + (b[1] - half) * k];
        let hi = [origin[0] + (b[2] + half) * k, origin[1] + (b[3] + half) * k];
        lo[0] < c[2] && hi[0] > c[0] && lo[1] < c[3] && hi[1] > c[1]
    };
    let placed: Vec<Placed> = lines.iter().filter(|l| on_card(l)).map(|l| Placed { stroke: &l.stroke, origin, fade: 1.0 }).collect();
    if placed.is_empty() {
        return;
    }
    out.push(Prim::Clip { rect: c, radius: card.shape[0], corner: card.shape[1] });
    ink::placed(out, theme, &placed, k / dpr, dpr, alpha);
    out.push(Prim::Unclip);
}

#[cfg(test)]
mod tests {
    use kb_domain::page_anchor::{At, PageAnchor};

    use super::*;

    /// P0-11：阅读页 PDF 批注（At::Pdf）不得混入白板书卡的页上笔迹预览。
    #[test]
    fn gather_excludes_pdf_page_annotations() {
        let book = Id(7);
        let mut pdf_stroke = Stroke::new(Id(1), Id(0), "highlighter", vec![[10.0, 20.0, 1.0], [100.0, 20.0, 1.0]]);
        pdf_stroke.page = Some(PageAnchor { note: book, at: At::Pdf { page: 0 }, home: [0.0, 0.0] });
        let mut note_stroke = Stroke::new(Id(2), Id(0), "pen", vec![[5.0, 5.0, 1.0], [30.0, 5.0, 1.0]]);
        note_stroke.page = Some(PageAnchor { note: book, at: At::Top, home: [10.0, 10.0] });
        let snap = Snapshot { strokes: [(pdf_stroke.id, pdf_stroke), (note_stroke.id, note_stroke)].into(), ..Snapshot::default() };

        let gathered = gather(&snap);
        let lines = gathered.get(&book).expect("普通页上笔迹应保留");
        assert_eq!(lines.len(), 1);
        assert_eq!(lines[0].stroke.id, Id(2), "At::Pdf 批注必须被排除");
    }
}
