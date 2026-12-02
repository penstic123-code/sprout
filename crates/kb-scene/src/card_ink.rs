//! 白板卡上的页上笔迹（design/editor.md「在页上画」）：卡露出的是编辑页的开头（标题 + 正文摘录），
//! 页上画的笔迹落在这一截里的，按同一个比例缩到卡上画出来，裁在卡里；落在卡外的不画。
//!
//! 换算规则（只这一条）：页面单位（page/mod.rs `ink_frame`，编辑页和聚焦看共用）按正文行高等比缩放——
//! 卡上一个页面单位 = 卡上正文行高 ÷ 沉浸页正文行高。
//! 为什么按正文行高、不按版心宽：卡上的字比页上放大了许多（卡是缩小的纸、字号不跟着缩），按宽缩的话
//! 画在文字下方的笔迹会缩到字的上面去；按行高缩，"在第几行字下面"在卡上还是第几行下面。
//! 竖直位置：笔迹存的是相对挂点的偏移，挂点是笔记里的某一块（页边挂块顶、字上挂那块里的字）。卡上的正文是压平、截断、
//! 换了字号重排的摘录，页上的绝对高度在卡上没有意义，所以笔迹放在"它挂的那块在卡正文里起的 y + 偏移 × 缩放"
//! （slots.rs 排正文时记下每块起在哪，`block_rows` 算）：空行块里的涂鸦在卡上就落在空出来的行里，不压字；
//! 挂的块不在摘录里（图片、分隔线、被截掉的）不画。挂在页顶的（标题那一带）仍按页上的位置放在字栏顶下。
//! 字上的挂点只认到块、不认到字（摘录里字的位置要在后台按卡宽再排一遍才知道）：放在块的首行，横向仍按页上的位置缩。
//! 点换成相对挂点，后台只备一次，每帧只换平移和缩放（同白板笔迹 ink/mod.rs）。
//! 线宽跟着比例缩，最细 [stroke] thin（ink/paint.rs 那一条）。远看（正文不显示的级别）不画。

use std::collections::HashMap;

use kb_domain::{Id, Snapshot, Stroke, markdown, page_anchor::{self, At}};
use kb_theme::{TextStyle, Theme};

use crate::{
    content::Content,
    draw::{Prim, Rect},
    ink::{follow, paint},
    measure,
    page::ink::{self, Placed},
    slots::Card,
};

/// 笔迹挂在哪：页顶（按页上的位置）、笔记里的第几块，或挂点的块已经找不到（不画）。
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Host {
    Top,
    Block(usize),
    Lost,
}

/// 一条页上笔迹：点相对挂点（页面单位）；home 是画下时挂点在页上的位置（横向用它，页顶的竖向也用它）；
/// bounds 是这些点的外接框（剔除用，同样相对挂点）。
#[derive(Clone)]
pub struct Line {
    pub stroke: Stroke,
    pub host: Host,
    pub home: [f64; 2],
    pub bounds: [f64; 4],
}

/// 快照里带 `page` 的笔迹按笔记分好（basis.rs 在后台按快照版本建一次）。按 id 排（快照是有序表），画的先后稳定。
/// 跳过阅读页 PDF 批注（`At::Pdf`），避免把 PDF 页面坐标的荧光笔/画笔误画到白板上的书卡表面。
pub fn gather(snap: &Snapshot) -> HashMap<Id, Vec<Line>> {
    let mut out: HashMap<Id, Vec<Line>> = HashMap::new();
    // 每篇有笔迹的笔记各取一次每块的文字（认块用）。
    let mut texts: HashMap<Id, Vec<String>> = HashMap::new();
    for s in snap.strokes.values() {
        let Some(a) = s.page.as_ref() else { continue };
        if matches!(a.at, At::Pdf { .. }) {
            continue;
        }
        let host = match a.at.key() {
            None => Host::Top,
            Some(key) => {
                let t = texts.entry(a.note).or_insert_with(|| snap.nodes.get(&a.note).map_or_else(Vec::new, |n| page_anchor::texts(&markdown::parse(&n.body))));
                page_anchor::find(t, key).map_or(Host::Lost, Host::Block)
            }
        };
        let bounds = follow::bounds(&s.points);
        out.entry(a.note).or_default().push(Line { stroke: s.clone(), host, home: a.home.map(|v| v as f64), bounds });
    }
    out
}

/// 卡正文里每块（笔记里第几块，含空行块）起在卡上的屏幕 y。room：正文槽的 [x, y, 宽]；k：屏幕像素 / 排版单位；n：看得见几行。
/// 起始行不在看得见的行里的块不返回（它的笔迹就不画）。折行按每个逻辑行单独折：和整段折出来的行一样，不用再折一遍整段。
pub fn block_rows(c: &Content, ts: &TextStyle, room: [f32; 3], k: f32, n: f32) -> Vec<(usize, f32)> {
    let (n, width) = (n as usize, room[2] / k);
    let mut first_row = Vec::new();
    let mut row = 0;
    for line in c.body.split('\n') {
        if row >= n {
            break;
        }
        first_row.push(row);
        row += measure::wrap(line, ts.size, ts.tracking, width, n).len();
    }
    let lh = ts.line(k);
    // 文末的空行块（起点超出正文）起在最后一行字下面空一行处。
    let start = |at: usize| if at > c.body.len() { Some(row + 1) } else { first_row.get(c.body[..at].matches('\n').count()).copied() };
    c.starts.iter().filter_map(|&(block, at)| start(at).filter(|r| *r < n).map(|r| (block, room[1] + r as f32 * lh))).collect()
}

/// 卡上的这一截页面里看得见的笔迹。text：卡的字栏（屏幕像素，slots.rs `text_box`）；rows：正文每块起在哪（`block_rows`）；
/// k：一个页面单位在卡上多少屏幕像素（卡上正文行高 ÷ 沉浸页正文行高，node.rs 算）；card：卡的矩形和形状（裁在里面）。
#[allow(clippy::too_many_arguments)]
pub fn paint(out: &mut Vec<Prim>, theme: &Theme, lines: &[Line], text: Rect, rows: &[(usize, f32)], k: f32, card: &Card, dpr: f32, alpha: f32) {
    if lines.is_empty() || k <= 0.0 {
        return;
    }
    let c = card.rect;
    // 笔迹的挂点在卡上哪里：页顶的照页上的位置，块上的竖向用块起的 y；块不在卡上（Lost 或没排出来）是 None。
    let origin = |l: &Line| -> Option<[f32; 2]> {
        let x = text[0] + l.home[0] as f32 * k;
        match l.host {
            Host::Top => Some([x, text[1] + l.home[1] as f32 * k]),
            Host::Block(b) => rows.iter().find(|(i, _)| *i == b).map(|&(_, y)| [x, y]),
            Host::Lost => None,
        }
    };
    let on_card = |l: &Line, o: [f32; 2]| {
        let half = paint::brush(theme, &l.stroke.tool).width * l.stroke.size.unwrap_or(1.0) / 2.0;
        let b = l.bounds.map(|v| v as f32);
        let lo = [o[0] + (b[0] - half) * k, o[1] + (b[1] - half) * k];
        let hi = [o[0] + (b[2] + half) * k, o[1] + (b[3] + half) * k];
        lo[0] < c[2] && hi[0] > c[0] && lo[1] < c[3] && hi[1] > c[1]
    };
    let placed: Vec<Placed> = lines.iter().filter_map(|l| origin(l).filter(|o| on_card(l, *o)).map(|origin| Placed { stroke: &l.stroke, origin, fade: 1.0 })).collect();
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

    /// 空行块里的涂鸦在卡上落在空出来的行：甲、乙之间的空行块起在甲下面空两行处，到乙前面正好 n 行；落在空行块的笔迹不压字。
    #[test]
    fn gap_block_starts_on_blank_card_lines() {
        let theme = kb_theme::load(&[]).unwrap();
        let ts = theme.look(kb_theme::Lod::Card, "note", &[], None, None, &[]).style.body;
        let c = Content::parse("", "甲\n\n\n\n乙\n", 0);
        assert_eq!(c.body, "甲\n\n\n\n乙");
        let rows = block_rows(&c, &ts, [0.0, 100.0, 400.0], 1.0, 12.0);
        let lh = ts.line(1.0);
        let y = |b: usize| rows.iter().find(|r| r.0 == b).map(|r| r.1).expect("块在卡上");
        assert_eq!((y(0), y(2)), (100.0, 100.0 + 4.0 * lh));
        assert_eq!(y(1), 100.0 + 2.0 * lh, "空行块从段间空行的下一行起");
        // 只露 3 行：乙在可见行外，不返回（笔迹不画）；空行块的起行在可见行内。
        let few = block_rows(&c, &ts, [0.0, 100.0, 400.0], 1.0, 3.0);
        assert!(few.iter().all(|r| r.0 != 2) && few.iter().any(|r| r.0 == 1));
        // 文末的空行块：起在最后一行字下面空一行处。
        let tail = Content::parse("", "甲\n\n\n\n", 0);
        let rows = block_rows(&tail, &ts, [0.0, 100.0, 400.0], 1.0, 12.0);
        assert_eq!(rows.iter().find(|r| r.0 == 1).map(|r| r.1), Some(100.0 + 2.0 * lh));
    }

    /// 页上画的圆缩到卡上还是圆：横竖同一个比例（k），不会压成扁椭圆。
    #[test]
    fn card_ink_keeps_the_circle_round() {
        let theme = kb_theme::load(&[]).unwrap();
        let (side, big) = (100.0_f64, 800.0_f32);
        let tside = side as f32;
        let st = Stroke::new(Id(1), Id(0), "pen", kb_domain::shape::ellipse([0.0, 0.0, side, side]));
        let line = Line { bounds: follow::bounds(&st.points), stroke: st, host: Host::Top, home: [0.0, 0.0] };
        let card = Card { rect: [0.0, 0.0, big, big], shape: [0.0, 1.0], missing: false };
        for k in [0.3_f32, 0.75, 1.4] {
            let mut out = Vec::new();
            paint(&mut out, &theme, &[line.clone()], [tside, tside, big, big], &[], k, &card, 1.0, 1.0);
            let pts: Vec<[f32; 2]> = out
                .iter()
                .flat_map(|p| match p {
                    Prim::Line { points, .. } => points.clone(),
                    Prim::Poly { rings, .. } | Prim::Area { rings, .. } => rings.concat(),
                    _ => Vec::new(),
                })
                .collect();
            assert!(!pts.is_empty());
            let span = |i: usize| pts.iter().map(|p| p[i]).fold(f32::MIN, f32::max) - pts.iter().map(|p| p[i]).fold(f32::MAX, f32::min);
            let ratio = span(0) / span(1);
            assert!((0.95..1.05).contains(&ratio), "k={k} 横竖比 {ratio}");
        }
    }
}
