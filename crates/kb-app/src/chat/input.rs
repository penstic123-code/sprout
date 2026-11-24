//! egui 输入框：聊天栏的消息草稿、API 密钥。框由 kb-ui 按主题 [ui.input] 画好了，
//! 这里只把字打在框里（透明、无边框，字号和颜色取同一个部件），所以看不出是 egui。摆法用 egui_layer::line_field。

use egui::{Id, Key, KeyboardShortcut, Modifiers, TextEdit};
use kb_scene::draw::Rect;
use kb_theme::Theme;

use crate::egui_layer::{bare, color32, line_field};

/// 消息草稿：回车发送，Shift+回车换行。返回这一帧是否要发送。
pub fn draft(ctx: &egui::Context, text: &mut String, rect: Rect, theme: &Theme, dpr: f32, focus: bool) -> bool {
    let resp = line_field(ctx, "chat-draft-area", rect, theme, dpr, |ui, size| {
        let edit = bare(TextEdit::multiline(text))
            .desired_rows(1)
            .return_key(KeyboardShortcut::new(Modifiers::SHIFT, Key::Enter))
            .id(Id::unique("chat-draft"));
        ui.add_sized(size, edit)
    });
    if focus {
        resp.request_focus();
    }
    resp.has_focus() && ctx.input(|i| i.key_pressed(Key::Enter) && !i.modifiers.shift)
}

/// API 密钥：密码样式（不回显）；没打字时提示已存密钥的末四位。
pub fn key(ctx: &egui::Context, text: &mut String, rect: Rect, theme: &Theme, dpr: f32, tail: Option<&str>) {
    let hint = theme.ui_style("input_hint", &[]).title;
    line_field(ctx, "chat-key-area", rect, theme, dpr, |ui, size| {
        let mut edit = bare(TextEdit::singleline(text)).password(true).id(Id::unique("chat-key"));
        if let Some(t) = tail {
            edit = edit.hint_text(egui::RichText::new(format!("••••{t}")).color(color32(hint.color.0).gamma_multiply(hint.opacity)));
        }
        ui.add_sized(size, edit)
    });
}
