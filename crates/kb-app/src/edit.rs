//! 卡片上的编辑：egui 输入框盖在标题和正文的位置上，跟着平移缩放走。
//! 只管"画输入框、改缓冲区、说编辑完没有"；保存（patch）由调用方做。

use egui::{Id, Key, TextEdit};
use kb_domain::Id as Uid;
use kb_scene::ui::{EditBox, Slot};

use crate::{
    egui_layer::{bare, esc_focused, focus_once, grab, untitled_hint, Ending},
    ops::Request,
};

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

    /// 无 `Cx` 依赖的刷盘收口（切页 / 退出窗口时用，保证绝不丢编辑内容）。
    pub fn into_requests(self) -> Vec<Request> {
        let mut out = Vec::new();
        if self.free {
            if self.body != self.start.1 {
                let first: String = self.body.lines().map(str::trim).find(|l| !l.is_empty()).unwrap_or("").chars().take(crate::canvas::TEXT_TITLE_CHARS).collect();
                let title = Some(first).filter(|t| !t.is_empty() && *t != self.start.0);
                out.push(Request::Patch { node: self.node, title, body: Some(self.body), resize: None });
            }
        } else {
            let title = Some(self.title).filter(|t| t.trim() != self.start.0.trim());
            let body = Some(self.body).filter(|b| *b != self.start.1);
            if title.is_some() || body.is_some() {
                out.push(Request::Patch { node: self.node, title, body, resize: None });
            }
        }
        if self.created {
            out.push(Request::Discard(self.node));
        }
        out
    }
}

/// 正在编辑的东西：一张卡、一条线的批注，或表格的一个格子（同一时刻只有一个，点外面只结束它）。
pub enum Editing {
    Card(Edit),
    Note(crate::note_edit::NoteEdit),
    Sheet(crate::sheet_edit::SheetEdit),
}

impl Editing {
    /// 无 `Cx` 依赖的刷盘收口（切页 / 退出窗口时用）。
    pub fn into_requests(self) -> Vec<Request> {
        match self {
            Editing::Card(e) => e.into_requests(),
            Editing::Note(e) => e.changed().into_iter().map(|note| Request::Connect { from: e.key.from, to: e.key.to, ty: Some(e.key.ty.clone()), note: Some(note), remove: false }).collect(),
            Editing::Sheet(e) => e.save().into_iter().collect(),
        }
    }
}

/// 编辑是否结束（Esc 或失焦；点到外面也由窗口那边判断）。
pub enum Outcome {
    Keep,
    Done,
}

/// boxes 是白板这一帧给的位置（单位物理像素），除以 dpr 就是 egui 的点。卡片在视野外就不画。
pub fn show(ctx: &egui::Context, theme: &kb_theme::Theme, e: &mut Edit, boxes: Option<&EditBox>, dpr: f32) -> Outcome {
    let Some(b) = boxes else { return Outcome::Keep };
    let body_id = Id::unique("edit-body");
    let was_fresh = e.fresh;
    let mut jump_to_body = false;
    let title_resp = if !e.free {
        let title = field(ctx, "edit-title-area", &b.title, dpr, |ui, size| ui.add_sized(size, bare(TextEdit::singleline(&mut e.title)).hint_text(untitled_hint(theme, b.title.color)).id(Id::unique("edit-title"))));
        if std::mem::take(&mut e.fresh) {
            grab(&title);
        }
        // 标题里回车、Tab：跳到正文。
        if title.lost_focus() && ctx.input(|i| i.key_pressed(Key::Enter) || i.key_pressed(Key::Tab)) {
            jump_to_body = true;
        }
        Some(title)
    } else {
        None
    };
    let body = field(ctx, "edit-body-area", &b.body, dpr, |ui, size| ui.add_sized(size, bare(TextEdit::multiline(&mut e.body)).id(body_id)));
    if jump_to_body {
        grab(&body);
    } else {
        focus_once(&body, &mut e.fresh);
    }
    let title_has = title_resp.as_ref().is_some_and(|r| r.has_focus());
    let title_lost = title_resp.as_ref().is_some_and(|r| r.lost_focus());
    let focused = title_has || title_lost || body.has_focus() || body.lost_focus();
    if let Some(end) = esc_focused(ctx, focused) {
        if matches!(end, Ending::Cancel) {
            (e.title, e.body) = e.start.clone();
        }
        return Outcome::Done;
    }
    // 失焦（例如点进 AI 聊天框或导航栏）自动提交释放编辑态，排除标题↔正文内部切换和刚打开的首帧。
    if !was_fresh && !jump_to_body && ((title_lost && !body.has_focus()) || (body.lost_focus() && !title_has)) {
        return Outcome::Done;
    }
    Outcome::Keep
}

/// 在 slot 的位置放一个无框输入框；字号、颜色跟着卡片上同一段文字（egui_layer::field）。
fn field(ctx: &egui::Context, name: &str, slot: &Slot, dpr: f32, add: impl FnOnce(&mut egui::Ui, [f32; 2]) -> egui::Response) -> egui::Response {
    let r = slot.rect.map(|v| v / dpr);
    crate::egui_layer::field(ctx, name, [r[0], r[1]], slot.color, slot.size / dpr, |ui| add(ui, [(r[2] - r[0]).max(1.0), (r[3] - r[1]).max(1.0)]))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// P0-1：切页或退出时 `Edit::into_requests()` 把未提交的标题/正文修改完整转成持久化命令；未改动时不发多余写操作。
    #[test]
    fn edit_into_requests_flushes_title_and_body_changes() {
        let unchanged = Edit::new(Uid(1), Uid(2), "原标题".into(), "原正文".into(), false);
        assert!(unchanged.into_requests().is_empty(), "未改动不应产生多余写入");

        let mut edited = Edit::new(Uid(1), Uid(2), "原标题".into(), "原正文".into(), false);
        edited.title = "新标题".into();
        edited.body = "新正文".into();
        let reqs = edited.into_requests();
        assert_eq!(reqs.len(), 1, "标题和正文同时修改应打包为一次原子 Patch 请求");
        match &reqs[0] {
            Request::Patch { node, title, body, .. } => {
                assert_eq!(*node, Uid(2));
                assert_eq!(title.as_deref(), Some("新标题"));
                assert_eq!(body.as_deref(), Some("新正文"));
            }
            _ => panic!("应产出 Request::Patch"),
        }
    }
}
