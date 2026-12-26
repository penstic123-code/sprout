//! 阅读页（design/reading.md 第 2、4 节，ui-redesign.md「阅读规矩」）：
//! - 左边书页右缘支持自由拖拽调整宽度（指针移到边缘变为双箭头，无多余提示，去掉右上角全屏钮）；
//! - 顶栏右侧：页码 · 选中即摘 · 本书白板（点击开关右侧分屏白板）· 目录（PDF 书签树 / 摘录索引）· 书内搜索（放大镜）；
//! - 选字摘录默认直接支持（像浏览器一样在有文字的 PDF 上拖即选字，不占单独按钮）；
//! - 正下方 5 颗悬浮工具：框选截图 · T 文字标注 · 荧光笔（再点/双击出颜色与粗细二级面板）· 画笔（再点/双击出颜色与粗细二级面板）· 橡皮擦；
//! - 选区正上方浮出 MarginNote 风格动作条：七种主题色和自选色，下排摘录、批注、闪卡、复制；
//!   文字摘录在原文留对应颜色半透明高亮条，框选摘录真正裁出高清 PNG 截图并在原文留彩色半透明实线框；点原文标注可定位对应卡片。

mod carry;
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
    use crate::read_page::BookStatus;

    /// 选中即摘的扳机：关着不摘；开着只摘够长的文字选区，框区域（图）要明确按摘。
    #[test]
    fn pick_take_needs_on_text_and_enough_chars() {
        let sel = |text: &str, cropped: bool| Sel { page: 0, rects: vec![], cfi: None, text: text.into(), quote: String::new(), cropped };
        assert!(!picks(false, &sel("选中的一段字", false)));
        assert!(picks(true, &sel("选中的一段字", false)));
        assert!(picks(true, &sel("两字", false)));
        assert!(!picks(true, &sel("单", false)));
        assert!(!picks(true, &sel("", false)));
        assert!(!picks(true, &sel("", true)));
    }

    #[test]
    fn a_selection_only_lifts_from_the_selected_lines_or_capture() {
        use super::{Lay, ReadTool};
        let mut r = Reading::new(super::Book { id: Id(1), title: "书".into(), file: "files/b.pdf".into(), status: BookStatus::Unread, category: None });
        let bounds = [50.0, 100.0, 450.0, 700.0];
        let lay = Lay { area: bounds, shown: vec![bounds], visible: vec![0], sizes: &[[200.0, 300.0]], top_bar_h: 40.0 };
        r.sel = Some(Sel { page: 0, rects: vec![[20., 200., 100., 10.], [20., 180., 30., 10.]], cfi: None, text: "两行".into(), quote: String::new(), cropped: false });
        r.tool = ReadTool::Select;
        assert!(r.on_selection(&lay, [100., 290.]));
        assert!(r.on_selection(&lay, [100., 330.]));
        assert!(!r.on_selection(&lay, [100., 310.]), "行距里可以起新选区");
        assert!(!r.on_selection(&lay, [190., 330.]), "最后一行尾部不能误拿起");
        r.tool = ReadTool::Highlighter;
        assert!(!r.on_selection(&lay, [100., 290.]));
        r.tool = ReadTool::Crop;
        r.sel.as_mut().unwrap().cropped = true;
        assert!(r.on_selection(&lay, [100., 290.]));
        #[cfg(feature = "shots")]
        {
            use crate::cross_drop::Source;
            use kb_ui::Input;
            let theme = kb_theme::load(&[]).unwrap();
            let snap = std::sync::Arc::new(Snapshot::default());
            let p = Some([100., 290.]);
            let press = Input { pointer: p, down: true, pressed: true, ..Default::default() };
            let lift = Input { pointer: Some([780., 25.]), released: true, ..Default::default() };
            let press = crate::shots::page_in(&theme, &snap, &press, (800, 600, 1.0));
            assert!(r.carry_selection(&press, &lay, p));
            assert_eq!(r.preflight(&lift, &theme, 1.0), Some(Source::Capture));
            let release = crate::shots::page_in(&theme, &snap, &lift, (800, 600, 1.0));
            assert!(r.carry_selection(&release, &lay, None));
            assert_eq!(r.take_drop(), Some((Source::Capture, [780., 25.])));
            assert!(r.take_drop().is_none());
            assert!(r.carry_selection(&press, &lay, p));
            let blur = Input::default();
            let blur = crate::shots::page_in(&theme, &snap, &blur, (800, 600, 1.0));
            assert!(r.carry_selection(&blur, &lay, None));
            assert!(r.take_drop().is_none() && r.sel.is_some());
        }
    }

    /// 书内搜索：再点放大镜、点关钮、Esc 三条关法都把查询、已交出的查询、命中一起清；再开是空的，不留旧字和旧数。
    #[test]
    fn every_way_of_closing_search_clears_query_submitted_and_hits() {
        use kb_reader::SearchHit;
        use kb_ui::Event;

        let snap = Snapshot::default();
        let opened = || {
            let mut r = Reading::new(super::Book { id: Id(1), title: "书".into(), file: "files/b.pdf".into(), status: BookStatus::Unread, category: None });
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

    #[test]
    fn board_open_button_and_set_full_clear_edge_full_split() {
        use kb_ui::Event;

        let snap = Snapshot::default();
        let mut r = Reading::new(super::Book { id: Id(1), title: "书".into(), file: "files/b.pdf".into(), status: BookStatus::Unread, category: None });
        let h = r.handle(&[Event::Clicked(id("board_open"))], &snap, &[], &[]);
        assert!(h.open_board);

        // 拖分屏缝到最右边折成全屏后，再用顶栏钮或切板打开分屏时应恢复默认分屏比例，而非卡在 1px。
        r.split = Some(0.995);
        r.set_full(true);
        assert_eq!(r.split_ratio(0.55), 1.0);
        r.set_full(false);
        assert!((r.split_ratio(0.55) - 0.55).abs() < 1e-6);

        // 正常手动拖过但未折成全屏的比例应保留。
        r.split = Some(0.42);
        r.set_full(true);
        r.set_full(false);
        assert!((r.split_ratio(0.55) - 0.42).abs() < 1e-6);
    }

    #[test]
    fn card_button_and_ai_cards_and_mode_buttons_work() {
        use kb_ui::Event;
        use crate::ops::Request;

        let snap = Snapshot::default();
        let mut r = Reading::new(super::Book { id: Id(1), title: "认知与设计".into(), file: "files/b.epub".into(), status: BookStatus::Unread, category: None });
        r.page_count = 4;
        r.last_current = 2;

        // 点左右翻页切换钮应同步当前页；再切回连续竖滚应同步滚动目标页。
        r.handle(&[Event::Clicked(id("mode"))], &snap, &[], &[]);
        assert!(r.paged);
        assert_eq!(r.current_page, 1);
        r.handle(&[Event::Clicked(id("page_next"))], &snap, &[], &[]);
        assert_eq!(r.current_page, 2);
        r.handle(&[Event::Clicked(id("page_prev"))], &snap, &[], &[]);
        assert_eq!(r.current_page, 1);
        r.handle(&[Event::Clicked(id("mode"))], &snap, &[], &[]);
        assert!(!r.paged);
        assert_eq!(r.sync_scroll_to_page, Some(1));

        // 选区按「制卡」发出带 flashcard=true 与 cfi 的 excerpt 命令。
        r.sel = Some(Sel {
            page: 1,
            rects: vec![[46.0, 620.0, 120.0, 20.0]],
            cfi: Some("epubcfi(/6/4!/4/2)".into()),
            text: "核心概念".into(),
            quote: "这一段核心概念很重要".into(),
            cropped: false,
        });
        r.handle(&[Event::Clicked(id("more_colors"))], &snap, &[], &[]);
        assert!(r.palette_open);
        r.excerpt_hsv = Some([0., 1., 1.]);
        r.handle(&[Event::Slid(id("excerpt_palette").part("hue"), [0.5, 0.], true)], &snap, &[], &[]);
        assert_eq!(r.excerpt_color, "#00ffff");
        let theme = kb_theme::load(&[]).unwrap();
        assert_eq!(super::palette_rgba(&theme, &r.excerpt_color, theme.ui.read.mark).0, [0., 1., 1., 1.]);
        assert!(r.escape() && !r.palette_open && r.sel.is_some());
        let h = r.handle(&[Event::Clicked(id("card"))], &snap, &[], &[]);
        let (req, open_note) = h.excerpt.expect("应产出 excerpt 请求");
        assert!(!open_note);
        let Request::Act("excerpt", args, _) = req else { panic!("expected Act excerpt") };
        assert_eq!(args["flashcard"], true);
        assert_eq!(args["color"], "#00ffff");
        assert_eq!(args["cfi"], "epubcfi(/6/4!/4/2)");
        assert!(args.get("page").is_none());

        // 点顶栏「按摘录出卡」会产出 ai_cards 信号。
        let h2 = r.handle(&[Event::Clicked(id("ai_cards"))], &snap, &[], &[]);
        assert!(h2.ai_cards);
    }

    #[test]
    fn font_stepper_bounds_and_pdf_guard() {
        use kb_ui::Event;

        let snap = Snapshot::default();
        // PDF 不允许调节字号步进档。
        let mut pdf = Reading::new(super::Book { id: Id(1), title: "书".into(), file: "files/b.pdf".into(), status: BookStatus::Unread, category: None });
        let h_pdf = pdf.handle(&[Event::Clicked(id("font_up"))], &snap, &[], &[]);
        assert_eq!(h_pdf.font_step, None);
        assert_eq!(pdf.font_step, 0);

        // EPUB 应在 -3..=5 区间内步进并夹紧。
        let mut epub = Reading::new(super::Book { id: Id(2), title: "EPUB".into(), file: "files/b.epub".into(), status: BookStatus::Unread, category: None });
        for expected in 1..=5 {
            let h = epub.handle(&[Event::Clicked(id("font_up"))], &snap, &[], &[]);
            assert_eq!(h.font_step, Some(expected));
            assert_eq!(epub.font_step, expected);
        }
        let h_over = epub.handle(&[Event::Clicked(id("font_up"))], &snap, &[], &[]);
        assert_eq!(h_over.font_step, None);
        assert_eq!(epub.font_step, 5);

        for expected in (-3..5).rev() {
            let h = epub.handle(&[Event::Clicked(id("font_down"))], &snap, &[], &[]);
            assert_eq!(h.font_step, Some(expected));
        }
        let h_under = epub.handle(&[Event::Clicked(id("font_down"))], &snap, &[], &[]);
        assert_eq!(h_under.font_step, None);
        assert_eq!(epub.font_step, -3);
    }

    #[test]
    fn pages_click_opens_jump_commit_moves_and_escape_cancels() {
        use kb_ui::Event;

        let snap = Snapshot::default();
        let mut r = Reading::new(super::Book { id: Id(1), title: "书".into(), file: "files/b.pdf".into(), status: BookStatus::Unread, category: None });
        r.page_count = 5;
        r.last_current = 2;

        r.handle(&[Event::Clicked(id("pages"))], &snap, &[], &[]);
        assert_eq!(r.page_jump.as_ref().map(|j| j.text.as_str()), Some("2"));
        assert!(r.escape());
        assert!(r.page_jump.is_none());

        // 连续竖滚模式下跳页到第 3 页（0 起始为 2），超界夹到末页，非法输入不改页码。
        r.commit_page_jump("3");
        assert_eq!(r.sync_scroll_to_page, Some(2));
        r.commit_page_jump("99");
        assert_eq!(r.sync_scroll_to_page, Some(4));
        r.sync_scroll_to_page = None;
        r.commit_page_jump("0");
        r.commit_page_jump("abc");
        assert_eq!(r.sync_scroll_to_page, None);

        // 左右翻页模式下直接切 current_page。
        r.paged = true;
        r.commit_page_jump("4");
        assert_eq!(r.current_page, 3);
    }

    #[test]
    fn ctrl_c_copy_extracts_selected_text_unless_cropped_or_editing() {
        let mut r = Reading::new(super::Book { id: Id(1), title: "书".into(), file: "files/b.pdf".into(), status: BookStatus::Unread, category: None });
        r.sel = Some(Sel {
            page: 0,
            rects: vec![[10.0, 20.0, 40.0, 12.0]],
            cfi: None,
            text: "选中的文本".into(),
            quote: "前后文".into(),
            cropped: false,
        });

        let ctx = egui::Context::default();
        let raw_copy = egui::RawInput { events: vec![egui::Event::Copy], ..Default::default() };
        let mut copied = None;
        ctx.run_pass(raw_copy, |ctx| copied = r.take_copy_event(ctx, false)).textures_delta.clear();
        assert!(matches!(copied, Some(super::field::CopySelection::Text(t)) if t == "选中的文本"));

        // Ctrl+C 按键同样生效。
        let raw_key = egui::RawInput {
            events: vec![egui::Event::Key { key: egui::Key::C, physical_key: None, pressed: true, repeat: false, modifiers: egui::Modifiers::COMMAND }],
            ..Default::default()
        };
        let mut copied2 = None;
        ctx.run_pass(raw_key, |ctx| copied2 = r.take_copy_event(ctx, false)).textures_delta.clear();
        assert!(matches!(copied2, Some(super::field::CopySelection::Text(t)) if t == "选中的文本"));

        // 跳页输入打开时 / 框选截图时不应拦截复制。
        r.page_jump = Some(crate::egui_layer::LineEdit::new("1"));
        let raw_blocked = egui::RawInput { events: vec![egui::Event::Copy], ..Default::default() };
        let mut blocked = None;
        ctx.run_pass(raw_blocked, |ctx| blocked = r.take_copy_event(ctx, false)).textures_delta.clear();
        assert!(blocked.is_none());

        r.page_jump = None;
        r.sel.as_mut().unwrap().cropped = true;
        let action = r.handle(&[kb_ui::Event::Clicked(super::id("copy"))], &Default::default(), &[], &[]);
        assert!(action.excerpt.is_none() && action.crop.is_some_and(|job| job.copy_intent.is_some()));
        let raw_crop = egui::RawInput { events: vec![egui::Event::Copy], ..Default::default() };
        let mut cropped_res = None;
        ctx.run_pass(raw_crop, |ctx| cropped_res = r.take_copy_event(ctx, false)).textures_delta.clear();
        let Some(super::field::CopySelection::Crop(job)) = cropped_res else { panic!("应只复制框选图片") };
        assert!(job.copy_intent.is_some() && job.args.is_null());
        assert_eq!(job.rect, [10.0, 20.0, 40.0, 12.0]);
        assert!(r.sel.is_some());
    }
}

/// 借截图夹具的 `page_in` 搭页面输入，所以只在带 `shots` 功能时编。
#[cfg(all(test, feature = "shots"))]
mod frame_tests {
    use std::{collections::HashMap, sync::Arc};

    use kb_domain::{Id, Snapshot};
    use kb_ui::{Input, Key, UiState};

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
            let mut r = Reading::new(Book { id: Id(7), title: "测试书".into(), file: "files/b.pdf".into(), status: crate::read_page::BookStatus::Unread, category: None });
            let (mut state, mut nav) = (UiState::default(), Nav::new());
            // `readings` 还没回来前不提前记第 1 页（免得盖掉旧进度）。
            let (drawn, _) = layers::run(&pass, &mut state, &mut nav, |ui| r.frame(ui, &f, &sizes, &layers, &[], &[], false, None));
            assert!(drawn.requests.is_empty());

            r.resume(initial);
            // 收到二次 `readings` 回包（例如写回后的回包）不会重置进度。
            r.resume(Some(2));

            let (drawn, _) = layers::run(&pass, &mut state, &mut nav, |ui| r.frame(ui, &f, &sizes, &layers, &[], &[], false, None));
            assert_eq!(drawn.requests.len(), 1);
            assert!(matches!(drawn.requests[0], Request::Reading(Some((Id(7), 1)))));

            // 停在同一页继续画帧不会重复发 `Request::Reading`。
            let (drawn, _) = layers::run(&pass, &mut state, &mut nav, |ui| r.frame(ui, &f, &sizes, &layers, &[], &[], false, None));
            assert!(drawn.requests.is_empty());
        }
    }

    #[test]
    fn paged_mode_keyboard_navigation_and_contextual_ai_cards_visibility() {
        use crate::{layers::{self, Pass}, page::Nav};

        let theme = kb_theme::load(&[]).expect("内置主题");
        let snap = Arc::new(Snapshot::default());
        let sizes = [[540.0, 740.0], [540.0, 740.0], [540.0, 740.0]];
        let layers = HashMap::new();

        // 上下文露面规则：无摘录时 top_bar 不放出 ai_cards；有摘录时出现；A- / A+ 仅 EPUB 出现。
        let bar_none = top_bar::place(&theme, 1.0, [0.0, 0.0, 640.0, 800.0], false, false);
        assert!(bar_none.ai_cards.is_none());
        assert!(bar_none.font_down.is_none() && bar_none.font_up.is_none());
        let bar_some = top_bar::place(&theme, 1.0, [0.0, 0.0, 640.0, 800.0], true, true);
        assert!(bar_some.ai_cards.is_some());
        assert!(bar_some.font_down.is_some() && bar_some.font_up.is_some());

        // 左右翻页模式下键盘 ArrowRight / PageUp 翻页，并居中落在顶底栏之间。
        let mut r = Reading::new(Book { id: Id(8), title: "翻页书".into(), file: "files/b.epub".into(), status: crate::read_page::BookStatus::Unread, category: None });
        r.resume(Some(1));
        r.paged = true;
        let (mut state, mut nav) = (UiState::default(), Nav::new());

        let mut next_input = Input::default();
        next_input.keys.push(Key::ArrowRight);
        let f1 = crate::shots::page_in(&theme, &snap, &next_input, (1280, 800, 1.0));
        let pass1 = Pass { theme: &theme, input: &next_input, dpr: 1.0, now: 0.0, reduced: true, win: f1.win, search: None, zen: true, peek: false };
        let (drawn, _) = layers::run(&pass1, &mut state, &mut nav, |ui| r.frame(ui, &f1, &sizes, &layers, &[], &[], true, None));
        assert_eq!(r.current_page, 1);
        assert!(matches!(drawn.requests.as_slice(), [Request::Reading(Some((Id(8), 2)))]));
        assert!(r.turn_rects[0].is_some() && r.turn_rects[1].is_some());

        let mut prev_input = Input::default();
        prev_input.keys.push(Key::PageUp);
        let f2 = crate::shots::page_in(&theme, &snap, &prev_input, (1280, 800, 1.0));
        let pass2 = Pass { theme: &theme, input: &prev_input, dpr: 1.0, now: 0.0, reduced: true, win: f2.win, search: None, zen: true, peek: false };
        let (drawn, _) = layers::run(&pass2, &mut state, &mut nav, |ui| r.frame(ui, &f2, &sizes, &layers, &[], &[], true, None));
        assert_eq!(r.current_page, 0);
        assert!(matches!(drawn.requests.as_slice(), [Request::Reading(Some((Id(8), 1)))]));
    }

    #[test]
    fn page_jump_egui_field_escape_cancels_and_enter_jumps() {
        let theme = kb_theme::load(&[]).expect("内置主题");
        let snap = Arc::new(Snapshot::default());
        let input = Input::default();
        let f = crate::shots::page_in(&theme, &snap, &input, (1280, 800, 1.0));
        let mut r = Reading::new(Book { id: Id(9), title: "跳页书".into(), file: "files/b.pdf".into(), status: crate::read_page::BookStatus::Unread, category: None });
        r.paged = true;
        r.page_count = 6;
        r.current_page = 0;
        r.last_current = 1;
        r.pages_rect = Some([200.0, 16.0, 270.0, 50.0]);
        let mut requests = Vec::new();

        // 1) 打开跳页输入后按 Esc 取消，不跳转。
        r.page_jump = Some(crate::egui_layer::LineEdit::new("4").selecting());
        let ctx = egui::Context::default();
        ctx.run_pass(egui::RawInput::default(), |ctx| {
            r.field(ctx, &f, &mut requests);
        }).textures_delta.clear();
        assert!(r.page_jump.is_some());
        let esc_in = egui::RawInput {
            events: vec![egui::Event::Key { key: egui::Key::Escape, physical_key: None, pressed: true, repeat: false, modifiers: egui::Modifiers::NONE }],
            ..Default::default()
        };
        ctx.run_pass(esc_in, |ctx| {
            r.field(ctx, &f, &mut requests);
        }).textures_delta.clear();
        assert!(r.page_jump.is_none());
        assert_eq!(r.current_page, 0);

        // 2) 打开跳页输入，设成 "3"，按 Enter 提交 -> 跳到第 3 页（0 起始为 2）。
        r.page_jump = Some(crate::egui_layer::LineEdit::new("3").selecting());
        let ctx2 = egui::Context::default();
        ctx2.run_pass(egui::RawInput::default(), |ctx| {
            r.field(ctx, &f, &mut requests);
        }).textures_delta.clear();
        let enter_in = egui::RawInput {
            events: vec![egui::Event::Key { key: egui::Key::Enter, physical_key: None, pressed: true, repeat: false, modifiers: egui::Modifiers::NONE }],
            ..Default::default()
        };
        ctx2.run_pass(enter_in, |ctx| {
            r.field(ctx, &f, &mut requests);
        }).textures_delta.clear();
        assert!(r.page_jump.is_none());
        assert_eq!(r.current_page, 2);
    }

    #[test]
    fn book_search_closes_on_single_escape_when_focused() {
        let theme = kb_theme::load(&[]).expect("内置主题");
        let snap = Arc::new(Snapshot::default());
        let input = Input::default();
        let f = crate::shots::page_in(&theme, &snap, &input, (1280, 800, 1.0));
        let mut r = Reading::new(Book { id: Id(10), title: "置身事内".into(), file: "files/a.pdf".into(), status: crate::read_page::BookStatus::Unread, category: None });
        r.search.open = true;
        r.search.fresh = true;
        r.search.input_rect = Some([100.0, 16.0, 260.0, 48.0]);
        r.search.query = "财政".into();

        let ctx = egui::Context::default();
        let mut reqs = Vec::new();
        ctx.run_pass(egui::RawInput::default(), |ctx| { r.field(ctx, &f, &mut reqs); }).textures_delta.clear();
        assert!(r.search.open);

        let esc = egui::RawInput {
            events: vec![egui::Event::Key { key: egui::Key::Escape, physical_key: None, pressed: true, repeat: false, modifiers: egui::Modifiers::NONE }],
            ..Default::default()
        };
        ctx.run_pass(esc, |ctx| { r.field(ctx, &f, &mut reqs); }).textures_delta.clear();
        assert!(!r.search.open);
        assert!(r.search.query.is_empty());
    }
}
