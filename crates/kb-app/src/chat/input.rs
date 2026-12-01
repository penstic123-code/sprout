//! egui 输入框：聊天栏的消息草稿（密钥框在设置页，settings_page/）。框由 kb-ui 按主题 [ui.input] 画好了，
//! 这里只把字打在框里（透明、无边框，字号和颜色取同一个部件），所以看不出是 egui。摆法用 egui_layer::line_field。

use egui::{Id, Key, KeyboardShortcut, Modifiers, TextEdit};
use kb_scene::draw::Rect;
use kb_theme::Theme;

use crate::egui_layer::{bare, field};

/// 消息草稿：回车发送，Shift+回车换行。rect 是文字区（物理像素，高 = 行数 × 行高，view.rs 按上一帧的行数留好）。
/// 超过主题 `[ui.input_draft]` 的最多行数时框不再长，里面滚动。返回（这一帧是否要发送，现在的行数）。
pub fn draft(ctx: &egui::Context, text: &mut String, rect: Rect, theme: &Theme, dpr: f32, focus: bool) -> (bool, u32) {
    let t = theme.ui_style("input", &[]).title;
    let r = rect.map(|v| v / dpr);
    let (w, h) = ((r[2] - r[0]).max(1.0), (r[3] - r[1]).max(1.0));
    let mut rows = 1;
    let resp = field(ctx, "chat-draft-area", [r[0], r[1]], t.color.0, t.size, t.weight, |ui| {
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
        crate::egui_layer::grab(&resp);
    }
    (resp.has_focus() && ctx.input(|i| i.key_pressed(Key::Enter) && !i.modifiers.shift), rows)
}
