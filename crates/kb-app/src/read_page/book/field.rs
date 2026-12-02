//! 阅读页里的 egui 输入框：书内搜索、书页上的 T 文字标注（提交笔迹也在这）。


use kb_domain::page_anchor::{At, PageAnchor};
use serde_json::json;

use super::*;
use crate::{
    egui_layer::{bare, line_field},
    ops::Request,
    overlays::PageIn,
};

impl Reading {
    pub(super) fn commit_text_draft(&mut self, td: TextDraft, rev: u64, requests: &mut Vec<Request>) {
        let text = td.text.trim().to_string();
        if text.is_empty() {
            return;
        }
        let anchor = PageAnchor { note: self.book.id, at: At::Pdf { page: td.page }, home: [0.0, 0.0] };
        let pts = vec![[f64::from(td.at[0]), f64::from(td.at[1]), 1.0], [f64::from(td.at[0] + 1.0), f64::from(td.at[1]), 1.0]];
        requests.push(Request::Draw(json!({
            "brush": "pen",
            "color": self.pen_color,
            "size": WIDTHS[self.pen_width].1,
            "note": text,
            "points": pts,
            "page": anchor,
        })));
        self.pending_draw.push((rev, InkStroke {
            page: td.page,
            highlighter: false,
            color: self.pen_color.clone(),
            size: WIDTHS[self.pen_width].1,
            label: Some(text),
            points: vec![td.at, [td.at[0] + 1.0, td.at[1]]],
        }));
    }

    /// egui 输入框：书内搜索输入 & 书页 T 文字标注输入。
    pub fn field(&mut self, ctx: &egui::Context, f: &PageIn, requests: &mut Vec<Request>) {
        if self.search.open
            && let Some(rect) = self.search.input_rect
        {
            let before = self.search.query.clone();
            let resp = line_field(ctx, "read_book_search", rect, f.theme, f.dpr, "chat_target_find", |ui, size| {
                ui.add_sized(size, bare(egui::TextEdit::singleline(&mut self.search.query)))
            });
            if std::mem::take(&mut self.search.fresh) {
                crate::egui_layer::grab(&resp);
            }
            if self.search.query != before {
                let q = self.search.query.trim().to_string();
                if q.is_empty() {
                    self.search.hits.clear();
                    self.search.submitted.clear();
                } else if q != self.search.submitted {
                    self.search.submitted = q.clone();
                    self.want_search = Some(q);
                }
            }
            if resp.lost_focus() && ctx.input(|i| i.key_pressed(egui::Key::Enter)) && !self.search.hits.is_empty() {
                self.step_search(1);
                crate::egui_layer::grab(&resp);
            }
        }
        if let Some(td) = self.text_draft.as_mut() {
            let rect = td.rect;
            let resp = line_field(ctx, "read_text_note", rect, f.theme, f.dpr, "chat_input", |ui, size| {
                ui.add_sized(size, bare(egui::TextEdit::singleline(&mut td.text).hint_text("文字标注")))
            });
            // 收尾键规则全程序一处（egui_layer::ending）：回车、Esc、点到外面都是存；刚打开那帧不算。
            let ending = td.ending || crate::egui_layer::ending(ctx, &resp) == crate::egui_layer::Ending::Commit;
            if std::mem::take(&mut td.fresh) {
                crate::egui_layer::grab(&resp);
            } else if ending
                && let Some(done) = self.text_draft.take()
            {
                self.commit_text_draft(done, f.snap.rev, requests);
            }
        }
    }
}
