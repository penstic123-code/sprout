//! 白板之上各层的钮真点得到：每层取一颗，指着、按下、松开三帧（走窗口那一个入口 `layers::run`）后收到它的事件。
//! 守的是 kb-ui 的默认登记（`Ui::hold`：画出来的面、摆的控件自动归所在的层）——去掉它，这些钮那块在命中表里归白板，一颗都点不到。

use kb_domain::Snapshot;
use kb_theme::Theme;
use kb_ui::{Event, Input, Ui, UiState};

use crate::{chat::ChatPane, layers, measure::Measure, page::Nav, paint};

const WIN: [f32; 2] = [1600.0, 1000.0];
const D: f32 = 1.5;
const AREA: [f32; 4] = [400.0, 60.0, 1600.0, 1000.0];

/// 在 p 点一下，draw 每帧照样摆；返回松手那一帧的事件。nav 给了就由它画导航（不给 = 沉浸，不画）。
fn click(theme: &Theme, p: [f32; 2], nav: Option<&mut Nav>, mut draw: impl FnMut(&mut Ui)) -> Vec<Event> {
    let mut st = UiState::default();
    let zen = nav.is_none();
    let mut own = Nav::new();
    let nav = nav.unwrap_or(&mut own);
    let p = Some(p);
    let frames = [Input { pointer: p, ..Default::default() }, Input { pointer: p, pressed: true, down: true, ..Default::default() }, Input { pointer: p, released: true, ..Default::default() }];
    let mut events = Vec::new();
    for (k, input) in frames.iter().enumerate() {
        let pass = layers::Pass { theme, input, dpr: D, now: k as f64, reduced: true, win: WIN, search: None, zen, peek: false };
        events = layers::run(&pass, &mut st, nav, &mut draw).1.events;
    }
    events
}

#[test]
fn drop_hints_dont_reflow_the_bar_or_intercept_release() {
    use crate::{cross_drop::{Source, Target, target}, page::{BOARD, Opens}};
    let theme = kb_theme::load(&[]).unwrap();
    for (win, d) in [([800.0, 560.0], 1.0), (WIN, D), ([1920.0, 1080.0], 1.5)] {
        let mut nav = Nav::new();
        let mut st = UiState::default();
        let mut draw = |nav: &mut Nav, input: &Input, zen, now| {
            let pass = layers::Pass { theme: &theme, input, dpr: d, now, reduced: true, win, search: None, zen, peek: zen };
            layers::run(&pass, &mut st, nav, |_| {}).1
        };
        draw(&mut nav, &Input::default(), false, 0.0);
        let old = nav.rects.clone();
        let center = |page| kb_ui::geom::centre(nav.rect_of(page).unwrap());
        let (flash, board, plan, inbox, read) = (center(Opens::Cards), center(Opens::Page(BOARD)), center(Opens::Plan), center(Opens::Inbox), center(Opens::Read));
        let fab = layers::chat_fab(&theme, win, d);
        nav.zones.chat = Some(fab);
        nav.zones.source = Some(Source::Inbox);
        let input = Input { pointer: Some(flash), down: true, ..Default::default() };
        let out = draw(&mut nav, &input, false, 0.1);
        assert!(out.events.is_empty());
        assert!(!out.animating, "减少动态效果时不应继续驱动动效");
        assert_eq!(old, nav.rects, "悬停不能挤动窄窗的图标");
        for (source, p, goal) in [
            (Source::Inbox, flash, Target::Flash), (Source::Flash, board, Target::Board),
            (Source::Inbox, board, Target::Board), (Source::Board, inbox, Target::Inbox),
            (Source::Tray, plan, Target::Plan), (Source::Board, read, Target::Cancel),
            (Source::List, flash, Target::Flash), (Source::List, plan, Target::Plan),
            (Source::Scheduled, board, Target::Board), (Source::Scheduled, plan, Target::Cancel),
            (Source::Board, board, Target::Cancel), (Source::Frame, flash, Target::Cancel),
            (Source::Excerpt, inbox, Target::Inbox), (Source::Capture, plan, Target::Cancel),
            (Source::Flash, kb_ui::geom::centre(fab), Target::Chat),
        ] {
            assert_eq!(target(&nav, source, p), Some(goal));
        }
        assert_eq!(target(&nav, Source::Capture, kb_ui::geom::centre(fab)), None);
        let release = Input { pointer: Some(flash), released: true, ..Default::default() };
        let out = draw(&mut nav, &release, true, 0.2);
        assert!(nav.clicked(&out.events).is_none(), "拖动不能顺带点开导航");
        assert_eq!(target(&nav, Source::Excerpt, flash), Some(Target::Flash));
        nav.zones.source = None;
        draw(&mut nav, &Input::default(), true, 0.3);
        assert!(nav.rects.is_empty());
        // 阅读页的顶部工具和导航条在同一带。只有从窗口顶边叫出导航才换条。
        let at = |y| Input { pointer: Some([board[0], y * d]), ..Default::default() };
        draw(&mut nav, &at(28.0), true, 0.4);
        assert!(nav.rects.is_empty());
        draw(&mut nav, &at(2.0), true, 0.5);
        assert_eq!(nav.rects, old);
        draw(&mut nav, &at(28.0), true, 0.6);
        assert_eq!(nav.rects, old);
        draw(&mut nav, &at(84.0), true, 0.7);
        assert!(nav.rects.is_empty());
    }
}

#[test]
fn receipt_clicks_stay_with_the_card_and_operation_that_were_shown() {
    use crate::{float_window::Peek, notice::{Receipt, Action}};
    let theme = kb_theme::load(&[]).unwrap();
    let mut nav = Nav::new();
    let strip = layers::nav_strip(&theme, WIN, D);
    let ns = theme.ui_style("notice", &[]);
    let y = strip[3] + (theme.ui_style("nav_strip", &[]).padding * 2.0 + theme.ui_style("notice_action", &[]).size[1] / 2.0) * D;
    let message = "已制成闪卡";
    let save = |nav: &mut Nav, n| {
        nav.notice.saved(Receipt::new(message, Some(Peek::Card(kb_domain::Id(n))), &serde_json::json!({ "op": n.to_string() })));
    };
    let (w, _) = layers::run_bare(&theme, &mut UiState::default(), &Input::default(), D, 0.0, true, |ui| {
        let action = ui.text_width("notice_action", "查看") + theme.ui_style("notice_action", &[]).padding * 2.0 * D;
        let left = (WIN[0] + ui.text_width("notice", message) + ns.padding * D) / 2.0 - action;
        [left + action / 2.0, left + action * 1.5]
    });
    save(&mut nav, 12);
    let ev = click(&theme, [w[0], y], Some(&mut nav), |_| {});
    assert!(nav.notice.wake(&theme).is_none(), "悬停期间回执不应消失");
    assert!(matches!(nav.notice.take_action(&ev), Some(Action::View(Peek::Card(kb_domain::Id(12))))));
    assert!(nav.notice.take_action(&ev).is_none());
    save(&mut nav, 13);
    let ev = click(&theme, [w[1], y], Some(&mut nav), |_| {});
    save(&mut nav, 14);
    assert!(nav.notice.take_action(&ev).is_none(), "旧回执按钮不能撤销下一次操作");
    let ev = click(&theme, [w[1], y], Some(&mut nav), |_| {});
    assert!(matches!(nav.notice.take_action(&ev), Some(Action::Undo(op)) if op == "14"));
}

#[test]
fn every_layer_takes_its_clicks() {
    let theme = kb_theme::load(&[]).expect("内置主题");
    let snap = Snapshot::default();
    let mut m = Measure::default();
    let icon = theme.ui_style("icon_button", &[]);
    let (side, gap) = (icon.size[0] * D, icon.padding * D);

    // TOOLBAR：板上「AI 改了 N 张」的 ✓。
    let chat = ChatPane { changed: Some(crate::turn_changes::Changed { ops: vec!["x".into()], n: 13, boards: Vec::new() }), ..ChatPane::default() };
    let ai = crate::ai_board::AiBoard::default();
    let text_w = (paint::width(&mut m, &theme, "AI 改了 13 张", &theme.ui_style("board_count", &[]).title).ceil() + 1.0) * D;
    let left = (AREA[0] + AREA[2] - (text_w + 2.0 * side + 4.0 * gap)) / 2.0;
    let p = [left + 2.0 * gap + text_w + side / 2.0, AREA[1] + 2.5 * gap + side / 2.0];
    let ev = click(&theme, p, None, |ui| ui.layer(layers::TOOLBAR, |ui| crate::ai_board_view::buttons(ui, crate::ai_board_view::row(&ai, &chat, &snap, None), &theme, AREA, D, &mut m)));
    assert_eq!(crate::ai_board_view::clicked(&ev, &snap, None), Some(crate::ai_board_view::Act::Accept), "AI 条的 ✓");

    // CRUMBS：右上的缩放「150%」（点回 100%）；钮右边贴着白板那块的右缘。
    let zs = theme.ui_style("board_zoom", &[]);
    let bar = theme.ui_style("board_bar", &[]);
    let p = [AREA[2] - zs.padding * D, AREA[1] + bar.padding * D + bar.size[1] * D / 2.0];
    let mut status = crate::board_status::Status::default();
    let ev = click(&theme, p, None, |ui| ui.layer(layers::CRUMBS, |ui| status.frame(ui, &theme, &snap, &[], 1.5, AREA, 0.0, D)));
    assert!(ev.contains(&Event::Clicked(crate::board_status::zoom_id())), "缩放钮");

    // LINES：圈中笔迹的「存为图片」（条放在圈的上方，钮在条里左上）。
    let fb = theme.ui_style("float_bar", &[]);
    let (pad, btn) = (fb.padding * D, theme.ui_style("float_btn", &[]).size.map(|v| v * D));
    let sel = [800.0, 500.0, 1000.0, 600.0];
    let [x0, y0] = crate::float_bar::place(sel, [btn[0] + pad * 2.0, btn[1] + pad * 2.0], [pad, fb.size[0] * D, fb.size[1] * D], AREA[0], WIN, false);
    let p = [x0 + pad + btn[0] / 2.0, y0 + pad + btn[1] / 2.0];
    let mut bar = crate::stroke_bar::StrokeBar::default();
    let ev = click(&theme, p, None, |ui| ui.layer(layers::LINES, |ui| bar.frame(ui, &crate::stroke_bar::In { theme: &theme, bounds: Some(sel), with_cards: false, d: D, side: AREA[0], win: WIN })));
    assert!(crate::stroke_bar::save_clicked(&ev), "存为图片");

    // CHAT：聊天收起后左下角叫回的圆钮。
    let fab = layers::chat_fab(&theme, WIN, D);
    let mut pane = ChatPane::startup();
    let ev = click(&theme, kb_ui::geom::centre(fab), None, |ui| {
        ui.layer(layers::CHAT, |ui| {
            crate::chat::view::draw(ui, &mut pane, &theme, WIN, D, &snap, &mut |_, _| None);
        })
    });
    assert!(ev.contains(&Event::Clicked(crate::chat::view::id("unfold"))), "聊天叫回钮");

    // NAV：导航条正中那一项；状态条的撤销（钮贴在条右缘，条在导航下面）。
    let strip = layers::nav_strip(&theme, WIN, D);
    let mut nav = Nav::new();
    let ev = click(&theme, kb_ui::geom::centre(strip), Some(&mut nav), |_| ());
    assert!(ev.iter().any(|e| matches!(e, Event::Picked(i, _) if *i == layers::nav_id())), "导航项");
    let ns = theme.ui_style("notice", &[]);
    let (g, h, ib) = (ns.padding * D, ns.size[1] * D, theme.ui_style("icon_button", &[]).size.map(|v| v * D));
    let p = [WIN[0] - g - ib[0] / 2.0, strip[3] + g + h + g / 2.0 + ib[1] / 2.0];
    let mut nav = Nav::new();
    nav.notice.show("删了 1 张", true);
    let ev = click(&theme, p, Some(&mut nav), |_| ());
    assert!(nav.notice.undo_clicked(&ev), "状态条的撤销");
    assert!(!nav.notice.undo_clicked(&ev), "同一条回执只能消费一次");
}

#[test]
fn chat_close_slides_to_zero_and_does_not_leave_an_editor() {
    let theme = kb_theme::load(&[]).unwrap();
    let mut st = UiState::default();
    let mut nav = Nav::new();
    let mut pane = ChatPane::default();
    let snap = Snapshot::default();
    let mut width = |now, folded| {
        let input = Input::default();
        let pass = layers::Pass { theme: &theme, input: &input, dpr: D, now, reduced: false, win: WIN, search: None, zen: true, peek: false };
        let mut w = 0.0;
        pane.folded = folded;
        layers::run(&pass, &mut st, &mut nav, |ui| {
            let side = layers::chat_panel(&theme, pane.expanded_width(&theme, WIN[0] / D), WIN, D);
            let shell = ui.panel(kb_ui::Id::new("slide_check"), side, "chat", folded, |_, _| {});
            w = shell[2] - shell[0];
            let fields = crate::chat::view::draw(ui, &mut pane, &theme, WIN, D, &snap, &mut |_, _| None);
            if folded { assert!(fields.draft.is_none()); }
        });
        w
    };
    let full = width(0.0, false);
    width(1.0, true);
    let mid = width(1.08, true);
    assert!(mid > 0.0 && mid < full);
    assert_eq!(width(2.0, true), 0.0);
}
