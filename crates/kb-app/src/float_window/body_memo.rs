//! 浮窗里的「记一笔」：一块空白，egui 打字区盖在内容区上；关窗时有字就建一张卡落进收集盒，没字什么都不建。
//! 字的规矩（第一行是标题、其余是正文、空白不建）只在这里；开关窗、落点在 mod.rs / board_page.rs。

use egui::TextEdit;
use kb_theme::Theme;
use serde_json::json;

use super::win::{Content, FloatWin};
use crate::{egui_layer::{bare, field, focus_once}, ops::Request};

/// 这一笔写成的新卡请求：空白（只有空格换行）是 None，不建空卡。第一行当标题，其余去掉首尾空白当正文。
pub(super) fn request(text: &str) -> Option<Request> {
    let text = text.trim();
    let (title, body) = text.split_once('\n').unwrap_or((text, ""));
    (!title.is_empty()).then(|| Request::act("create", json!({ "title": title.trim(), "body": body.trim() })))
}

/// 打字区：内容区去掉主题的边距，多行、无框；刚开的第一帧把光标放进去。
pub(super) fn show(ctx: &egui::Context, w: &mut FloatWin, theme: &Theme, dpr: f32) {
    let Content::Memo { text, fresh } = &mut w.content else { return };
    let st = theme.ui_style("window_memo", &[]);
    let (pad, t) = (st.padding * dpr, st.title);
    let c = w.canvas_rect;
    let r = [c[0] + pad, c[1] + pad, c[2] - pad, c[3] - pad].map(|v| v / dpr);
    let size = [(r[2] - r[0]).max(1.0), (r[3] - r[1]).max(1.0)];
    let resp = field(ctx, &format!("memo-{}", w.id), [r[0], r[1]], t.color.0, t.size, t.weight, |ui| ui.add_sized(size, bare(TextEdit::multiline(text))));
    focus_once(&resp, fresh);
}

#[cfg(test)]
mod tests {
    use super::request;

    #[test]
    fn blank_memo_makes_nothing_and_first_line_is_the_title() {
        assert!(request(" \n  ").is_none());
        let Some(crate::ops::Request::Act(name, args, _)) = request("买牛奶\n\n  周五前 ") else { panic!("有字就建卡") };
        assert_eq!((name, args["title"].as_str(), args["body"].as_str()), ("create", Some("买牛奶"), Some("周五前")));
    }
}
