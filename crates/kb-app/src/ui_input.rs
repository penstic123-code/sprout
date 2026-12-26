//! winit 的窗口事件 → kb-ui 的一帧输入。按下 / 松开 / 滚轮 / 按键在两帧之间累积，画一帧时取走。

use kb_ui::{Input, Key};
use winit::{
    event::{ElementState, MouseButton, MouseScrollDelta, WindowEvent},
    keyboard::{Key as WKey, NamedKey},
};

/// 滚轮一格滚多少逻辑像素（触控板给的是像素，不用它）。
const WHEEL_LINE: f32 = 48.0;

#[derive(Default)]
pub struct UiInput {
    now: Input,
}

impl UiInput {
    /// typing：egui 的输入框正拿着键盘，这时按键不给 kb-ui（回车是发送、Tab 在框里）。
    pub fn on_event(&mut self, event: &WindowEvent, dpr: f32, typing: bool, shift: bool) {
        let i = &mut self.now;
        match event {
            WindowEvent::CursorMoved { position, .. } => i.pointer = Some([position.x as f32, position.y as f32]),
            WindowEvent::CursorLeft { .. } => i.pointer = None,
            WindowEvent::MouseInput { state, button: MouseButton::Left, .. } => {
                let down = *state == ElementState::Pressed;
                i.down = down;
                i.pressed |= down;
                i.shift |= down && shift;
                i.released |= !down;
            }
            WindowEvent::MouseInput { state: ElementState::Released, button: MouseButton::Right, .. } => i.context = true,
            WindowEvent::MouseWheel { delta, .. } => {
                // 往上滚（y > 0）是看更早的内容，kb-ui 的 wheel 正数是看更靠下的。
                i.wheel -= match delta {
                    MouseScrollDelta::LineDelta(_, y) => y * WHEEL_LINE * dpr,
                    MouseScrollDelta::PixelDelta(p) => p.y as f32,
                };
            }
            WindowEvent::KeyboardInput { event, .. } if event.state == ElementState::Pressed && !typing => {
                let key = match &event.logical_key {
                    WKey::Named(NamedKey::Tab) => Some(if shift { Key::BackTab } else { Key::Tab }),
                    WKey::Named(NamedKey::Enter) => Some(Key::Enter),
                    WKey::Named(NamedKey::Space) => Some(Key::Space),
                    WKey::Named(NamedKey::Escape) => Some(Key::Escape),
                    WKey::Named(NamedKey::ArrowLeft) => Some(Key::ArrowLeft),
                    WKey::Named(NamedKey::ArrowRight) => Some(Key::ArrowRight),
                    WKey::Named(NamedKey::PageUp) => Some(Key::PageUp),
                    WKey::Named(NamedKey::PageDown) => Some(Key::PageDown),
                    _ => None,
                };
                i.keys.extend(key);
            }
            _ => {}
        }
    }

    /// 窗口失焦时清掉按住态，避免切回窗口后控件误判鼠标仍按下。
    pub fn blur(&mut self) {
        self.now.down = false;
        self.now.pressed = false;
        self.now.released = false;
        self.now.shift = false;
    }

    pub fn cancel_drag(&mut self) {
        self.blur();
        self.now.keys.retain(|&k| k != Key::Escape);
    }

    pub fn holding(&self) -> bool {
        self.now.down && !self.now.released && !self.now.keys.contains(&Key::Escape)
    }

    /// 取走这一帧的输入：位置和按着的状态留下，"这一帧发生了"的标记清掉。
    pub fn take(&mut self) -> Input {
        let out = self.now.clone();
        self.now = Input { pointer: out.pointer, down: out.down, ..Input::default() };
        out
    }
}
