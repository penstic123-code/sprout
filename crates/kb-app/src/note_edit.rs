//! 线上的批注输入框：egui 输入框盖在线的中点上（衬底由白板铺），跟着平移缩放走，照卡片编辑（edit.rs）的做法。
//! 只管"画输入框、改缓冲区、说写完没有"；保存（connect 带 note，空 = 清掉）由调用方做。

use egui::{Align2, Id, Key, TextEdit};
use kb_domain::Id as Uid;
use kb_scene::{edge_hit::EdgeLine, Board};
use kb_theme::Theme;

use crate::{edit::Outcome, egui_layer::{bare, field}};

pub struct NoteEdit {
    pub from: Uid,
    pub to: Uid,
    pub ty: String,
    /// 开始时线上的说明（没变就不存）。
    pub was: Option<String>,
    pub text: String,
    /// 刚进入编辑：第一帧把光标放进去。
    fresh: bool,
}

impl NoteEdit {
    pub fn new(line: &EdgeLine) -> Self {
        Self { from: line.from, to: line.to, ty: line.ty.clone(), was: line.note.clone(), text: line.note.clone().unwrap_or_default(), fresh: true }
    }

    /// 要存的说明；没改就是 None。空串 = 清掉。
    pub fn changed(&self) -> Option<String> {
        let now = self.text.trim();
        (now != self.was.as_deref().unwrap_or("")).then(|| now.to_string())
    }
}

/// 回车或 Esc 写完。线不在这一帧画出来的线里（滚出视野、被删）就不显示，缓冲区留着。zoom 是白板此刻的缩放，dpr 换物理像素。
pub fn show(ctx: &egui::Context, e: &mut NoteEdit, board: &Board, theme: &Theme, zoom: f32, dpr: f32) -> Outcome {
    let Some(line) = board.edge_lines().iter().find(|l| l.from == e.from && l.to == e.to) else { return Outcome::Keep };
    let s = &theme.edge;
    let (size, w) = ((s.note_size * zoom).max(s.note_min), s.note_width * zoom);
    let mid = line.mid().map(|v| v / dpr);
    let r = field(ctx, "edge-note-area", [mid[0] - w / 2.0, mid[1] - size * s.note_line / 2.0], s.note_color.0, size, |ui| {
        ui.add_sized([w, size * s.note_line], bare(TextEdit::singleline(&mut e.text)).align(Align2::CENTER_CENTER).id(Id::unique("edge-note")))
    });
    if e.fresh {
        r.request_focus();
        e.fresh = false;
    }
    if ctx.input(|i| i.key_pressed(Key::Escape) || (r.lost_focus() && i.key_pressed(Key::Enter))) { Outcome::Done } else { Outcome::Keep }
}
