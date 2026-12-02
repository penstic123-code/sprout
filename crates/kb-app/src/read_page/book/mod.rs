//! 阅读页（design/reading.md 第 2、4 节，ui-redesign.md「阅读规矩」）：
//! - 左边书页右缘支持自由拖拽调整宽度（指针移到边缘变为双箭头，无多余提示，去掉右上角全屏钮）；
//! - 顶栏右侧：页码 · 本书白板（点击唤起独立可缩放书籍白板弹窗 / 跳转主白板）· 目录（PDF 书签树 / 摘录索引）· 书内搜索（放大镜）；
//! - 选字摘录默认直接支持（像浏览器一样在有文字的 PDF 上拖即选字，不占单独按钮）；
//! - 正下方 5 颗悬浮工具：框选截图 · T 文字标注 · 荧光笔（再点/双击出颜色与粗细二级面板）· 画笔（再点/双击出颜色与粗细二级面板）· 橡皮擦；
//! - 选区正上方浮出 MarginNote 风格动作条：[●黄 ●绿 ●蓝 ●粉 ●紫] [摘] [注]；
//!   文字摘录在原文留对应颜色半透明高亮条，框选摘录真正裁出高清 PNG 截图并在原文留彩色半透明实线框；点原文标注可定位对应卡片。

mod dock;
mod dots;
mod excerpt;
mod field;
mod input;
mod pages;
mod place;
mod search_bar;
mod sel_bar;
mod state;
mod toc;
mod top_bar;
mod touch;
mod view;

use kb_ui::id::Id as UiId;
use super::{Book, data::Mark};
use excerpt::*;
pub use place::*;
pub use state::*;

fn id(part: &str) -> UiId {
    UiId::new("read_book").part(part)
}


#[cfg(test)]
mod tests {
    use std::collections::HashSet;

    use kb_domain::{Id, Snapshot, Stroke, page_anchor::{At, PageAnchor}};

    use super::{Reading, Sel, excerpt::picks, id, input::hit_pdf_strokes};

    /// 选中即摘的扳机：关着不摘；开着只摘够长的文字选区，框区域（图）要明确按摘。
    #[test]
    fn pick_take_needs_on_text_and_enough_chars() {
        let sel = |text: &str, cropped: bool| Sel { page: 0, rects: vec![], text: text.into(), quote: String::new(), cropped };
        assert!(!picks(false, &sel("选中的一段字", false)));
        assert!(picks(true, &sel("选中的一段字", false)));
        assert!(picks(true, &sel("两字", false)));
        assert!(!picks(true, &sel("单", false)));
        assert!(!picks(true, &sel("", false)));
        assert!(!picks(true, &sel("", true)));
    }

    /// 书内搜索：再点放大镜、点关钮、Esc 三条关法都把查询、已交出的查询、命中一起清；再开是空的，不留旧字和旧数。
    #[test]
    fn every_way_of_closing_search_clears_query_submitted_and_hits() {
        use kb_reader::SearchHit;
        use kb_ui::Event;

        let snap = Snapshot::default();
        let opened = || {
            let mut r = Reading::new(super::Book { id: Id(1), title: "书".into(), file: "files/b.pdf".into() });
            r.search.open = true;
            r.search.query = "字".into();
            r.search.submitted = "字".into();
            r.search.hits = vec![SearchHit { page: 0, rects: vec![], snippet: String::new() }];
            r
        };
        let cleared = |r: &Reading| !r.search.open && r.search.query.is_empty() && r.search.submitted.is_empty() && r.search.hits.is_empty();

        for close in [id("search"), id("search_close")] {
            let mut r = opened();
            r.handle(&[Event::Clicked(close)], &snap, &[], &[]);
            assert!(cleared(&r));
        }
        let mut r = opened();
        assert!(r.escape());
        assert!(cleared(&r));
        // 再点放大镜重开：是空条。
        r.handle(&[Event::Clicked(id("search"))], &snap, &[], &[]);
        assert!(r.search.open && r.search.query.is_empty() && r.search.hits.is_empty());
    }

    /// P0-11：PDF 橡皮擦按点到线段距离命中（快速直线荧光笔中段也能擦中），且严格隔离页码与书本。
    #[test]
    fn pdf_eraser_hits_stroke_segments_and_isolates_pages() {
        let book = Id(10);
        let mut st = Stroke::new(Id(1), Id(0), "highlighter", vec![[0.0, 100.0, 1.0], [200.0, 100.0, 1.0]]);
        st.page = Some(PageAnchor { note: book, at: At::Pdf { page: 1 }, home: [0.0, 0.0] });
        let snap = Snapshot { strokes: [(st.id, st)].into(), ..Snapshot::default() };

        let mut hit = HashSet::new();
        hit_pdf_strokes(&snap, book, 1, [100.0, 104.0], 10.0, &mut hit);
        assert!(hit.contains(&Id(1)));

        let mut other_page = HashSet::new();
        hit_pdf_strokes(&snap, book, 0, [100.0, 100.0], 10.0, &mut other_page);
        assert!(other_page.is_empty());

        let mut far = HashSet::new();
        hit_pdf_strokes(&snap, book, 1, [100.0, 130.0], 10.0, &mut far);
        assert!(far.is_empty());
    }
}

/// 借截图夹具的 `page_in` 搭页面输入，所以只在带 `shots` 功能时编。
#[cfg(all(test, feature = "shots"))]
mod frame_tests {
    use std::{collections::HashMap, sync::Arc};

    use kb_domain::{Id, Snapshot};
    use kb_ui::{Input, UiState};

    use crate::ops::Request;

    use super::*;

    /// 打开新书或停在第 1 页不翻页时，`resume` 回来后第一帧就会记一次 `Request::Reading(Some((book, 1)))`，后续帧不重复发。
    #[test]
    fn opening_book_on_page_one_records_reading_once_without_flipping() {
        use crate::{layers::{self, Pass}, page::Nav};

        let theme = kb_theme::load(&[]).expect("内置主题");
        let snap = Arc::new(Snapshot::default());
        let input = Input::default();
        let f = crate::shots::page_in(&theme, &snap, &input, (1280, 800, 1.0));
        let pass = Pass { theme: &theme, input: &input, dpr: 1.0, now: 0.0, reduced: true, win: f.win, search: None, zen: true, peek: false };
        let sizes = [[600.0, 800.0], [600.0, 800.0]];
        let layers = HashMap::new();

        for initial in [None, Some(1)] {
            let mut r = Reading::new(Book { id: Id(7), title: "测试书".into(), file: "files/b.pdf".into() });
            let (mut state, mut nav) = (UiState::default(), Nav::new());
            // `readings` 还没回来前不提前记第 1 页（免得盖掉旧进度）。
            let (drawn, _) = layers::run(&pass, &mut state, &mut nav, |ui| r.frame(ui, &f, &sizes, &layers, &[], &[]));
            assert!(drawn.requests.is_empty());

            r.resume(initial);
            // 收到二次 `readings` 回包（例如写回后的回包）不会重置进度。
            r.resume(Some(2));

            let (drawn, _) = layers::run(&pass, &mut state, &mut nav, |ui| r.frame(ui, &f, &sizes, &layers, &[], &[]));
            assert_eq!(drawn.requests.len(), 1);
            assert!(matches!(drawn.requests[0], Request::Reading(Some((Id(7), 1)))));

            // 停在同一页继续画帧不会重复发 `Request::Reading`。
            let (drawn, _) = layers::run(&pass, &mut state, &mut nav, |ui| r.frame(ui, &f, &sizes, &layers, &[], &[]));
            assert!(drawn.requests.is_empty());
        }
    }
}
