//! 卡片上的编辑：egui 输入框盖在标题和正文的位置上，跟着平移缩放走。
//! 只管"画输入框、改缓冲区、说编辑完没有"；保存（patch）由调用方做。

use egui::{Id, Key, TextEdit};
use kb_domain::Id as Uid;
use kb_scene::ui::{EditBox, Slot};

use crate::egui_layer::{bare, esc, focus_once, untitled_hint, Ending};

pub struct Edit {
    pub inst: Uid,
    pub node: Uid,
    pub title: String,
    pub body: String,
    /// 开始编辑时的标题和正文：保存只发和它不同的字段，别人在这期间改的不会被旧值盖回去。
    pub start: (String, String),
    /// 自由文字（功能 text）：只编正文，标题保存时取正文第一行（canvas.rs save_card）。
    pub free: bool,
    /// 刚进入编辑：第一帧把光标放进标题（自由文字放进正文）。
    fresh: bool,
    /// 刚新建的卡（Created 回来时进的编辑）：结束时还是空的就删掉（canvas.rs save_card）。
    pub created: bool,
}

impl Edit {
    pub fn new(inst: Uid, node: Uid, title: String, body: String, free: bool) -> Self {
        Self { inst, node, start: (title.clone(), body.clone()), title, body, free, fresh: true, created: false }
    }
}

/// 正在编辑的东西：一张卡、一条线的批注，或表格的一个格子（同一时刻只有一个，点外面只结束它）。
pub enum Editing {
    Card(Edit),
    Note(crate::note_edit::NoteEdit),
    Sheet(crate::sheet_edit::SheetEdit),
}

/// 编辑是否结束（Esc；点到外面由窗口那边判断）。
pub enum Outcome {
    Keep,
    Done,
}

/// boxes 是白板这一帧给的位置（单位物理像素），除以 dpr 就是 egui 的点。卡片在视野外就不画。
pub fn show(ctx: &egui::Context, theme: &kb_theme::Theme, e: &mut Edit, boxes: Option<&EditBox>, dpr: f32) -> Outcome {
    let Some(b) = boxes else { return Outcome::Keep };
    let body_id = Id::unique("edit-body");
    if !e.free {
        let title = field(ctx, "edit-title-area", &b.title, dpr, |ui, size| ui.add_sized(size, bare(TextEdit::singleline(&mut e.title)).hint_text(untitled_hint(theme, b.title.color)).id(Id::unique("edit-title"))));
        if std::mem::take(&mut e.fresh) {
            crate::egui_layer::grab(&title);
        }
        // 标题里回车、Tab：跳到正文。
        if title.lost_focus() && ctx.input(|i| i.key_pressed(Key::Enter) || i.key_pressed(Key::Tab)) {
            ctx.memory_mut(|m| m.request_focus(body_id));
        }
    }
    let body = field(ctx, "edit-body-area", &b.body, dpr, |ui, size| ui.add_sized(size, bare(TextEdit::multiline(&mut e.body)).id(body_id)));
    focus_once(&body, &mut e.fresh);
    match esc(ctx) {
        None => Outcome::Keep,
        Some(end) => {
            if matches!(end, Ending::Cancel) {
                (e.title, e.body) = e.start.clone();
            }
            Outcome::Done
        }
    }
}

/// 在 slot 的位置放一个无框输入框；字号、颜色跟着卡片上同一段文字（egui_layer::field）。
fn field(ctx: &egui::Context, name: &str, slot: &Slot, dpr: f32, add: impl FnOnce(&mut egui::Ui, [f32; 2]) -> egui::Response) -> egui::Response {
    let r = slot.rect.map(|v| v / dpr);
    crate::egui_layer::field(ctx, name, [r[0], r[1]], slot.color, slot.size / dpr, |ui| add(ui, [(r[2] - r[0]).max(1.0), (r[3] - r[1]).max(1.0)]))
}
