//! 阅读页里的 egui 输入框：书内搜索、书页上的 T 文字标注（提交笔迹也在这）。


use kb_domain::page_anchor::{At, PageAnchor};
use serde_json::json;

use super::*;
use crate::{
    egui_layer::{Ending, bare, line_field},
    ops::Request,
    overlays::PageIn,
};

pub(super) enum CopySelection { Text(String), Crop(CropJob) }

impl Reading {
    pub(super) fn commit_page_jump(&mut self, text: &str) {
        if self.page_count == 0 {
            return;
        }
        if let Ok(n) = text.trim().parse::<u32>()
            && n >= 1
        {
            let target = n.clamp(1, self.page_count as u32) - 1;
            self.jump_to_page(target);
        }
    }

    /// 检查当前是否触发 `Ctrl+C`（且无输入框抢占），返回选中文字或只复制的裁图任务。
    pub(super) fn take_copy_event(&self, ctx: &egui::Context, floats: bool) -> Option<CopySelection> {
        if floats
            || self.search.open
            || self.text_draft.is_some()
            || self.page_jump.is_some()
            || ctx.egui_wants_keyboard_input()
        {
            return None;
        }
        let pressed = ctx.input(|i| {
            i.events.iter().any(|e| {
                matches!(e, egui::Event::Copy)
                    || matches!(e, egui::Event::Key { key: egui::Key::C, pressed: true, modifiers, .. } if modifiers.command)
            }) || (i.modifiers.command && i.key_pressed(egui::Key::C))
        });
        if !pressed { return None; }
        self.copy_selection()
    }

    pub(super) fn copy_selection(&self) -> Option<CopySelection> {
        let s = self.sel.as_ref()?;
        if s.cropped && !self.is_epub {
            return Some(CopySelection::Crop(CropJob {
                page: s.page, rect: *s.rects.first()?, copy_intent: Some(crate::paste::ImageIntent::begin()),
                args: serde_json::Value::Null, open_note: false, tag: 0,
            }));
        }
        self.copy_text().map(|t| CopySelection::Text(t.to_owned()))
    }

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

    /// egui 输入框与阅读快捷键：跳页输入、书内搜索输入、书页 T 文字标注输入与 `Ctrl+C` 复制选区文字；返回是否复制了文字及待提交的裁图任务。
    pub fn field(&mut self, ctx: &egui::Context, f: &PageIn, requests: &mut Vec<Request>) -> (bool, Option<CropJob>) {
        if let (Some(mut jump), Some(rc)) = (self.page_jump.take(), self.pages_rect) {
            let pad = f.theme.ui_style("input", &[]).padding * f.dpr;
            let inner = [rc[0] + pad, rc[1], (rc[2] - pad).max(rc[0] + pad + 1.0), rc[3]];
            let resp = line_field(ctx, "read_page_jump", inner, f.theme, f.dpr, "input", |ui, size| {
                jump.edit(ui, size, "read_page_jump", |t| t.align(egui::Align2::CENTER_CENTER))
            });
            if ctx.input(|i| i.key_pressed(egui::Key::Escape)) {
                // Esc 取消跳页，不跳转。
            } else if jump.end(ctx, &resp) == Ending::Commit {
                self.commit_page_jump(&jump.text);
            } else {
                self.page_jump = Some(jump);
            }
        }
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
            if (resp.has_focus() || resp.lost_focus()) && ctx.input(|i| i.key_pressed(egui::Key::Escape)) {
                resp.surrender_focus();
                self.close_search();
            } else {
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
        }
        if let Some(td) = self.text_draft.as_mut() {
            let rect = td.rect;
            let resp = line_field(ctx, "read_text_note", rect, f.theme, f.dpr, "chat_input", |ui, size| {
                ui.add_sized(size, bare(egui::TextEdit::singleline(&mut td.text).hint_text("文字标注")))
            });
            // 收尾键规则全程序一处（egui_layer::ending）：回车、Esc、点到外面都是存；刚打开那帧不算。
            let ending = td.ending || crate::egui_layer::ending(ctx, &resp) == Ending::Commit;
            if std::mem::take(&mut td.fresh) {
                crate::egui_layer::grab(&resp);
            } else if ending
                && let Some(done) = self.text_draft.take()
            {
                self.commit_text_draft(done, f.snap.rev, requests);
            }
        }
        match self.take_copy_event(ctx, f.floats) {
            Some(CopySelection::Text(text)) => { ctx.copy_text(text); (true, None) }
            Some(CopySelection::Crop(job)) => (false, Some(job)),
            None => (false, None),
        }
    }
}
