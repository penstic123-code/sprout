//! 卡片上的编辑：egui 输入框盖在标题和正文的位置上，跟着平移缩放走。
//! 只管"画输入框、改缓冲区、说编辑完没有"；保存（patch）由调用方做。

use egui::{Color32, FontId, Id, Key, Margin, TextEdit};
use kb_domain::Id as Uid;
use kb_scene::{draw::Color, ui::{EditBox, Slot}};

pub struct Edit {
    pub inst: Uid,
    pub node: Uid,
    pub title: String,
    pub body: String,
    /// 刚进入编辑：第一帧把光标放进标题。
    fresh: bool,
}

impl Edit {
    pub fn new(inst: Uid, node: Uid, title: String, body: String) -> Self {
        Self { inst, node, title, body, fresh: true }
    }
}

/// 编辑是否结束（Esc；点到外面由窗口那边判断）。
pub enum Outcome {
    Keep,
    Done,
}

fn color32(c: Color) -> Color32 {
    let b = |v: f32| (v.clamp(0.0, 1.0) * 255.0).round() as u8;
    Color32::from_rgba_unmultiplied(b(c[0]), b(c[1]), b(c[2]), b(c[3]))
}

/// boxes 是白板这一帧给的位置（单位物理像素），除以 dpr 就是 egui 的点。卡片在视野外就不画。
pub fn show(ctx: &egui::Context, e: &mut Edit, boxes: Option<&EditBox>, dpr: f32) -> Outcome {
    let Some(b) = boxes else { return Outcome::Keep };
    let body_id = Id::unique("edit-body");
    let title = field(ctx, "edit-title-area", &b.title, dpr, |ui, size| ui.add_sized(size, bare(TextEdit::singleline(&mut e.title)).id(Id::unique("edit-title"))));
    if e.fresh {
        title.request_focus();
        e.fresh = false;
    }
    // 标题里回车：跳到正文。
    if title.lost_focus() && ctx.input(|i| i.key_pressed(Key::Enter)) {
        ctx.memory_mut(|m| m.request_focus(body_id));
    }
    field(ctx, "edit-body-area", &b.body, dpr, |ui, size| ui.add_sized(size, bare(TextEdit::multiline(&mut e.body)).id(body_id)));
    if ctx.input(|i| i.key_pressed(Key::Escape)) { Outcome::Done } else { Outcome::Keep }
}

/// 在 slot 的位置放一个无框输入框；字号、颜色跟着卡片上同一段文字，光标和选区用文字的颜色。
fn field(ctx: &egui::Context, name: &str, slot: &Slot, dpr: f32, add: impl FnOnce(&mut egui::Ui, [f32; 2]) -> egui::Response) -> egui::Response {
    let r = slot.rect.map(|v| v / dpr);
    let ink = color32(slot.color);
    egui::Area::new(Id::unique(name))
        .fixed_pos(egui::pos2(r[0], r[1]))
        .constrain(false)
        .show(ctx, |ui| {
            let v = ui.visuals_mut();
            v.override_text_color = Some(ink);
            v.text_cursor.stroke.color = ink;
            v.selection.bg_fill = ink.gamma_multiply(0.25);
            v.selection.stroke = egui::Stroke::NONE;
            ui.style_mut().override_font_id = Some(FontId::proportional(slot.size / dpr));
            add(ui, [(r[2] - r[0]).max(1.0), (r[3] - r[1]).max(1.0)])
        })
        .inner
}

/// 无框、无内边距：文字正好落在卡片上原来那段文字的位置。
fn bare(t: TextEdit<'_>) -> TextEdit<'_> {
    t.frame(egui::Frame::NONE).margin(Margin::ZERO)
}
