//! egui 输入框：聊天栏的消息草稿、API 密钥，白板工具条的搜索框。框由 kb-ui 按主题 [ui.input] 画好了，
//! 这里只把字打在框里（透明、无边框，字号和颜色取同一个部件），所以看不出是 egui。和卡片编辑框共用 egui_layer::field。

use egui::{Id, Key, KeyboardShortcut, Modifiers, TextEdit};
use kb_scene::draw::Rect;
use kb_theme::Theme;

use crate::egui_layer::{bare, color32, field};

/// 在 rect（物理像素）里垂直居中放一行高的输入框；字号和颜色取主题 [ui.input] 的 title。
fn area(ctx: &egui::Context, name: &str, rect: Rect, theme: &Theme, dpr: f32, add: impl FnOnce(&mut egui::Ui, [f32; 2]) -> egui::Response) -> egui::Response {
    let t = theme.ui_style("input", &[]).title;
    let line = t.size * t.line_height;
    let r = rect.map(|v| v / dpr);
    let y = (r[1] + r[3] - line) / 2.0;
    field(ctx, name, [r[0], y], t.color.0, t.size, |ui| add(ui, [(r[2] - r[0]).max(1.0), line]))
}

/// 消息草稿：回车发送，Shift+回车换行。返回这一帧是否要发送。
pub fn draft(ctx: &egui::Context, text: &mut String, rect: Rect, theme: &Theme, dpr: f32, focus: bool) -> bool {
    let resp = area(ctx, "chat-draft-area", rect, theme, dpr, |ui, size| {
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

/// 白板工具条的搜索框：一行。grab：这一帧把键盘焦点给它（Ctrl+F）。按 Esc 清空。
pub fn search(ctx: &egui::Context, text: &mut String, rect: Rect, theme: &Theme, dpr: f32, grab: bool) {
    let resp = area(ctx, "board-search-area", rect, theme, dpr, |ui, size| ui.add_sized(size, bare(TextEdit::singleline(text)).id(Id::unique("board-search"))));
    if grab {
        resp.request_focus();
    }
    if resp.has_focus() && ctx.input(|i| i.key_pressed(Key::Escape)) {
        text.clear();
    }
}

/// API 密钥：密码样式（不回显）；没打字时提示已存密钥的末四位。
pub fn key(ctx: &egui::Context, text: &mut String, rect: Rect, theme: &Theme, dpr: f32, tail: Option<&str>) {
    let hint = theme.ui_style("input_hint", &[]).title;
    area(ctx, "chat-key-area", rect, theme, dpr, |ui, size| {
        let mut edit = bare(TextEdit::singleline(text)).password(true).id(Id::unique("chat-key"));
        if let Some(t) = tail {
            edit = edit.hint_text(egui::RichText::new(format!("••••{t}")).color(color32(hint.color.0).gamma_multiply(hint.opacity)));
        }
        ui.add_sized(size, edit)
    });
}
