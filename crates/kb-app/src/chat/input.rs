//! 聊天栏里的 egui 输入框：消息草稿、API 密钥。框由 kb-ui 按主题 [ui.input] 画好了，
//! 这里只把字打在框里（透明、无边框，字号和颜色取同一个部件），所以看不出是 egui。做法同卡片编辑框（edit.rs）。

use egui::{Color32, FontId, Id, Key, KeyboardShortcut, Margin, Modifiers, TextEdit};
use kb_scene::draw::Rect;
use kb_theme::Theme;

fn color32(c: [f32; 4]) -> Color32 {
    let b = |v: f32| (v.clamp(0.0, 1.0) * 255.0).round() as u8;
    Color32::from_rgba_unmultiplied(b(c[0]), b(c[1]), b(c[2]), b(c[3]))
}

/// 在 rect（物理像素）里垂直居中放一行高的输入框。
fn area(ctx: &egui::Context, name: &str, rect: Rect, theme: &Theme, dpr: f32, add: impl FnOnce(&mut egui::Ui, [f32; 2]) -> egui::Response) -> egui::Response {
    let t = theme.ui_style("input", &[]).title;
    let line = t.size * t.line_height;
    let r = rect.map(|v| v / dpr);
    let y = (r[1] + r[3] - line) / 2.0;
    let ink = color32(t.color.0);
    egui::Area::new(Id::unique(name))
        .fixed_pos(egui::pos2(r[0], y))
        .constrain(false)
        .show(ctx, |ui| {
            let v = ui.visuals_mut();
            v.override_text_color = Some(ink);
            v.text_cursor.stroke.color = ink;
            v.selection.bg_fill = ink.gamma_multiply(0.25);
            v.selection.stroke = egui::Stroke::NONE;
            ui.style_mut().override_font_id = Some(FontId::proportional(t.size));
            add(ui, [(r[2] - r[0]).max(1.0), line])
        })
        .inner
}

/// 消息草稿：回车发送，Shift+回车换行。返回这一帧是否要发送。
pub fn draft(ctx: &egui::Context, text: &mut String, rect: Rect, theme: &Theme, dpr: f32, focus: bool) -> bool {
    let resp = area(ctx, "chat-draft-area", rect, theme, dpr, |ui, size| {
        let edit = TextEdit::multiline(text)
            .frame(egui::Frame::NONE)
            .margin(Margin::ZERO)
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
    area(ctx, "chat-key-area", rect, theme, dpr, |ui, size| {
        let mut edit = TextEdit::singleline(text).frame(egui::Frame::NONE).margin(Margin::ZERO).password(true).id(Id::unique("chat-key"));
        if let Some(t) = tail {
            edit = edit.hint_text(egui::RichText::new(format!("••••{t}")).color(color32(hint.color.0).gamma_multiply(hint.opacity)));
        }
        ui.add_sized(size, edit)
    });
}
