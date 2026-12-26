//! 点击的状态机：按下和松开都在同一个控件上才算点击；菜单收起的那一帧也挡住下面的控件（命中表，#21）。

use kb_ui::{Event, Flags, Icon, Id, Input, Rect, Ui, UiState};

const BTN: Rect = [10.0, 10.0, 110.0, 40.0];

fn frame(st: &mut UiState, input: Input, disabled: bool) -> Vec<Event> {
    let theme = kb_theme::load(&[]).unwrap();
    let mut ui = Ui::new(&theme, st, &input, 1.0, 0.0);
    ui.button(Id::new("b"), BTN, Some(Icon::Plus), "按钮", Flags { disabled, ..Flags::default() });
    ui.finish().events
}

fn at(x: f32, y: f32) -> Input {
    Input { pointer: Some([x, y]), ..Input::default() }
}

#[test]
fn click_needs_press_and_release_on_the_same_control() {
    let mut st = UiState::default();
    frame(&mut st, Input { down: true, pressed: true, ..at(50.0, 20.0) }, false);
    assert_eq!(frame(&mut st, Input { released: true, ..at(50.0, 20.0) }, false), vec![Event::Clicked(Id::new("b"))]);

    // 按在按钮上、移到外面松开：不算点击。
    frame(&mut st, Input { down: true, pressed: true, ..at(50.0, 20.0) }, false);
    assert!(frame(&mut st, Input { released: true, ..at(300.0, 300.0) }, false).is_empty());

    // 按在外面、移进来松开：也不算。
    frame(&mut st, Input { down: true, pressed: true, ..at(300.0, 300.0) }, false);
    assert!(frame(&mut st, Input { released: true, ..at(50.0, 20.0) }, false).is_empty());
}

#[test]
fn draft_title_preview_and_decision_buttons_are_separate() {
    use kb_ui::SuggestRow;
    let theme = kb_theme::load(&[]).unwrap();
    let id = Id::new("drafts");
    let cards = [
        SuggestRow { title: "同名问题，题目很长时要换到第二行", accepted: false },
        SuggestRow { title: "同名问题，题目很长时要换到第二行", accepted: false },
    ];
    for d in [1.0, 1.25, 1.5] {
        let mut state = UiState::default();
        let mut m = kb_text::Measurer::default();
        let paper = theme.ui_style("chat_ref", &[]);
        let total = kb_ui::suggest_height(&paper, &cards);
        let header = paper.size[1] + paper.band;
        let row = (total - header) / cards.len() as f32;
        let width = 224.0;
        let side = theme.ui_style("chat_tool_button", &[]).size[0];
        let yes = width - paper.padding / 2.0 - side / 2.0;
        let mut frame = |input: Input| {
            let mut ui = Ui::new(&theme, &mut state, &input, d, 0.0);
            let h = ui.suggest_strip(id, [0.0, 0.0], width * d, &cards, 1.0, &mut m);
            assert_eq!(h, total * d);
            ui.finish().events
        };
        frame(Input::default());
        for (x, y, event, i) in [
            (yes, header / 2.0, "all", 0),
            (side, header + row / 2.0, "open", 0),
            (yes, header + row * 1.5, "yes", 1),
            (yes - side, header + row / 2.0, "no", 0),
        ] {
            frame(Input { down: true, pressed: true, ..at(x * d, y * d) });
            assert_eq!(frame(Input { released: true, ..at(x * d, y * d) }), vec![Event::Picked(id.part(event), i)]);
        }
    }
}

#[test]
fn tiny_scroll_areas_keep_the_thumb_inside_the_track() {
    let theme = kb_theme::load(&[]).unwrap();
    for d in [1.0, 1.25, 1.5, 2.0] {
        for height in [1.0, 14.0, 28.0, 48.0] {
            let mut state = UiState::default();
            let input = Input { wheel: 1000.0, ..at(99.0, height * d / 2.0) };
            let mut ui = Ui::new(&theme, &mut state, &input, d, 0.0);
            let view = [0.0, 0.0, 100.0, height * d];
            let scrolled = ui.scroll(Id::new("short"), view, 300.0, |_, dy| dy);
            assert_eq!(scrolled, 300.0 - height * d);
            ui.finish();
        }
    }
}

#[test]
fn popup_ignores_parent_clip_but_respects_its_own_scrolled_viewport() {
    let theme = kb_theme::load(&[]).unwrap();
    let mut state = UiState::default();
    let mut run = |input: Input| {
        let mut ui = Ui::new(&theme, &mut state, &input, 1.0, 0.0);
        ui.clipped([0.0, 0.0, 5.0, 5.0], 0.0, |ui| {
            ui.popup(Id::new("p"), None, |ui| {
                ui.scroll(Id::new("scroll"), BTN, 100.0, |ui, dy| {
                    ui.button(Id::new("last"), [10.0, 80.0 - dy, 110.0, 110.0 - dy], None, "最后", Flags::default());
                });
                BTN
            });
        });
        ui.finish().events
    };
    run(Input::default());
    run(Input { down: true, pressed: true, ..at(50.0, 90.0) });
    assert!(run(Input { released: true, ..at(50.0, 90.0) }).is_empty());
    run(Input { wheel: 70.0, ..at(50.0, 20.0) });
    run(Input { down: true, pressed: true, ..at(50.0, 20.0) });
    assert_eq!(run(Input { released: true, ..at(50.0, 20.0) }), vec![Event::Clicked(Id::new("last"))]);
}

#[test]
fn closing_a_menu_does_not_click_what_is_under_the_pointer() {
    let theme = kb_theme::load(&[]).unwrap();
    const MENU: Rect = [10.0, 100.0, 110.0, 130.0];
    let run = |st: &mut UiState, input: Input| {
        let mut ui = Ui::new(&theme, st, &input, 1.0, 0.0);
        ui.menu(Id::new("m"), MENU, [0.0, 0.0, 400.0, 400.0], &["一", "二"], None, false);
        ui.button(Id::new("b"), BTN, None, "按钮", Flags::default());
        ui.finish().events
    };
    let mut st = UiState::default();
    run(&mut st, at(50.0, 115.0));
    run(&mut st, Input { down: true, pressed: true, ..at(50.0, 115.0) });
    run(&mut st, Input { released: true, ..at(50.0, 115.0) });
    // 菜单开着：按在外面的按钮上，菜单收起；松开时也不算点了按钮。
    assert!(run(&mut st, Input { down: true, pressed: true, ..at(50.0, 20.0) }).is_empty());
    assert!(run(&mut st, Input { released: true, ..at(50.0, 20.0) }).is_empty());
}
