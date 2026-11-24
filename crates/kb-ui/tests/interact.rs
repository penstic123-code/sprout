//! 点击、焦点的状态机：按下和松开都在同一个控件上才算点击；禁用的不响应；Tab 走焦点、回车激活。

use kb_ui::{Event, Flags, Icon, Id, Input, Key, Rect, Ui, UiState};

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
