//! 点击、焦点的状态机：按下和松开都在同一个控件上才算点击；禁用的不响应；Tab 走焦点、回车激活；
//! 叠着的层只有上面的拿到点击，菜单收起的那一帧也挡住（命中表，#21）。

use kb_ui::{Event, Flags, Icon, Id, Input, Key, Layer, Rect, Ui, UiState};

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
fn disabled_ignores_pointer_and_keys() {
    let mut st = UiState::default();
    frame(&mut st, Input { down: true, pressed: true, ..at(50.0, 20.0) }, true);
    assert!(frame(&mut st, Input { released: true, ..at(50.0, 20.0) }, true).is_empty());
    frame(&mut st, Input { keys: vec![Key::Tab], ..Input::default() }, true);
    assert!(frame(&mut st, Input { keys: vec![Key::Enter], ..Input::default() }, true).is_empty());
}

#[test]
fn tab_moves_focus_then_enter_activates() {
    let mut st = UiState::default();
    frame(&mut st, Input { keys: vec![Key::Tab], ..Input::default() }, false);
    assert_eq!(frame(&mut st, Input { keys: vec![Key::Enter], ..Input::default() }, false), vec![Event::Clicked(Id::new("b"))]);
}

#[test]
fn only_the_top_layer_gets_the_click() {
    let theme = kb_theme::load(&[]).unwrap();
    let (low, high) = (Id::new("low"), Id::new("high"));
    let run = |st: &mut UiState, input: Input| {
        let mut ui = Ui::new(&theme, st, &input, 1.0, 0.0);
        for (layer, id) in [(Layer(1), low), (Layer(2), high)] {
            ui.layer(layer, |ui| {
                ui.claim(BTN);
                ui.button(id, BTN, None, "按钮", Flags::default());
            });
        }
        ui.finish().events
    };
    let mut st = UiState::default();
    run(&mut st, at(50.0, 20.0));
    run(&mut st, Input { down: true, pressed: true, ..at(50.0, 20.0) });
    assert_eq!(run(&mut st, Input { released: true, ..at(50.0, 20.0) }), vec![Event::Clicked(high)]);
}

#[test]
fn closing_a_menu_does_not_click_what_is_under_the_pointer() {
    let theme = kb_theme::load(&[]).unwrap();
    const MENU: Rect = [10.0, 100.0, 110.0, 130.0];
    let run = |st: &mut UiState, input: Input| {
        let mut ui = Ui::new(&theme, st, &input, 1.0, 0.0);
        ui.menu(Id::new("m"), MENU, &["一", "二"], None, false);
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
