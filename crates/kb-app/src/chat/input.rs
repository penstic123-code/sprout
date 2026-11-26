//! egui 输入框：聊天栏的消息草稿、API 密钥。框由 kb-ui 按主题 [ui.input] 画好了，
//! 这里只把字打在框里（透明、无边框，字号和颜色取同一个部件），所以看不出是 egui。摆法用 egui_layer::line_field。

use egui::{Id, Key, KeyboardShortcut, Modifiers, TextEdit};
use kb_scene::draw::Rect;
use kb_theme::Theme;

use crate::egui_layer::{bare, color32, field, line_field};

/// 消息草稿：回车发送，Shift+回车换行。rect 是文字区（物理像素，高 = 行数 × 行高，view.rs 按上一帧的行数留好）。
/// 超过主题 `[ui.input_draft]` 的最多行数时框不再长，里面滚动。返回（这一帧是否要发送，现在的行数）。
pub fn draft(ctx: &egui::Context, text: &mut String, rect: Rect, theme: &Theme, dpr: f32, focus: bool) -> (bool, u32) {
    let t = theme.ui_style("input", &[]).title;
    let r = rect.map(|v| v / dpr);
    let (w, h) = ((r[2] - r[0]).max(1.0), (r[3] - r[1]).max(1.0));
    let mut rows = 1;
    let resp = field(ctx, "chat-draft-area", [r[0], r[1]], t.color.0, t.size, |ui| {
        let mut resp = None;
        egui::ScrollArea::vertical()
            .max_height(h)
            .auto_shrink([false, false])
            .show(ui, |ui| {
                let edit = bare(TextEdit::multiline(text))
                    .desired_width(w)
                    .desired_rows(1)
                    .return_key(KeyboardShortcut::new(Modifiers::SHIFT, Key::Enter))
                    .id(Id::unique("chat-draft"));
                let out = edit.show(ui);
                rows = out.galley.rows.len() as u32;
                resp = Some(out.response.response);
            });
        resp.expect("输入框一定画了")
    });
    if focus {
        resp.request_focus();
    }
    (resp.has_focus() && ctx.input(|i| i.key_pressed(Key::Enter) && !i.modifiers.shift), rows)
}

/// API 密钥：密码样式（不回显）；没打字时提示已存密钥的末四位。
pub fn key(ctx: &egui::Context, text: &mut String, rect: Rect, theme: &Theme, dpr: f32, tail: Option<&str>) {
    let hint = theme.ui_style("input_hint", &[]).title;
    line_field(ctx, "chat-key-area", rect, theme, dpr, "input", |ui, size| {
        let mut edit = bare(TextEdit::singleline(text)).password(true).id(Id::unique("chat-key"));
        if let Some(t) = tail {
            edit = edit.hint_text(egui::RichText::new(format!("••••{t}")).color(color32(hint.color.0).gamma_multiply(hint.opacity)));
        }
        ui.add_sized(size, edit)
    });
}
