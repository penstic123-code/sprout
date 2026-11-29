//! 窗口指针的唯一出口：kb-ui 这一帧报的样子和 egui 输入框要的样子在这里合成一个，交给 egui_winit 去设（它记着上次设过什么，
//! 指针出窗再回来也会重设）。别处不许自己调 `set_cursor`：两边各设各的会互相盖掉（输入框上的 I 形就丢了）。

use egui::CursorIcon;
use kb_ui::Cursor;

fn icon(c: Cursor) -> CursorIcon {
    match c {
        Cursor::Arrow => CursorIcon::Default,
        Cursor::Hand => CursorIcon::PointingHand,
        Cursor::Grab => CursorIcon::Grab,
        Cursor::Grabbing => CursorIcon::Grabbing,
        Cursor::Text => CursorIcon::Text,
        Cursor::Cross => CursorIcon::Crosshair,
        Cursor::ResizeEw => CursorIcon::ResizeHorizontal,
        Cursor::ResizeNs => CursorIcon::ResizeVertical,
        Cursor::ResizeNwSe => CursorIcon::ResizeNwSe,
        Cursor::ResizeNeSw => CursorIcon::ResizeNeSw,
    }
}

/// ours / held：`kb_ui::Output` 的 cursor、cursor_held；theirs：egui 这一帧要的（指着它的输入框是 I 形，别处是默认箭头）。
/// egui 的字画在最上面，它要的不是箭头就听它的；只有正拖着东西时不让（拖卡路过输入框还是握拳）。
pub fn resolve(ours: Cursor, held: bool, theirs: CursorIcon) -> CursorIcon {
    if !held && theirs != CursorIcon::Default { theirs } else { icon(ours) }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn text_field_wins_unless_dragging() {
        assert_eq!(resolve(Cursor::Arrow, false, CursorIcon::Text), CursorIcon::Text);
        assert_eq!(resolve(Cursor::Grabbing, true, CursorIcon::Text), CursorIcon::Grabbing);
        assert_eq!(resolve(Cursor::Hand, false, CursorIcon::Default), CursorIcon::PointingHand);
    }
}
