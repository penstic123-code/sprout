//! 线上的批注输入框：egui 输入框盖在线的中点上（衬底由白板铺），跟着平移缩放走，照卡片编辑（edit.rs）的做法。
//! 只管"画输入框、改缓冲区、说写完没有"；保存（connect 带 note，空 = 清掉）由调用方做。

use egui::{Align2, Id, TextEdit};
use kb_scene::{edge_hit::EdgeKey, Board};
use kb_theme::Theme;

use crate::{edit::Outcome, egui_layer::{bare, ending, field, focus_once, Ending}};

pub struct NoteEdit {
    pub key: EdgeKey,
    /// 开始时线上的说明（没变就不存）。
    pub was: Option<String>,
    pub text: String,
    /// 刚进入编辑：第一帧把光标放进去。
    fresh: bool,
}

impl NoteEdit {
    pub fn new(key: EdgeKey, was: Option<String>) -> Self {
        Self { key, text: was.clone().unwrap_or_default(), was, fresh: true }
    }

    /// 要存的说明；没改就是 None。空串 = 清掉。
    pub fn changed(&self) -> Option<String> {
        let now = self.text.trim();
        (now != self.was.as_deref().unwrap_or("")).then(|| now.to_string())
    }
}

/// 回车、Tab、点外面、Esc 写完（Esc 的意思见 egui_layer::esc）。线不在这一帧画出来的线里（滚出视野、被删）就不显示，缓冲区留着。zoom 是白板此刻的缩放，dpr 换物理像素。
/// 字号和白板铺的衬底（edge.rs note）同一条规则：note_size 乘缩放，不另取下限。
pub fn show(ctx: &egui::Context, e: &mut NoteEdit, board: &Board, theme: &Theme, zoom: f32, dpr: f32) -> Outcome {
    let Some(line) = board.hits().edges.lines.iter().find(|l| e.key.is(board.hits().edges.relation(l))) else { return Outcome::Keep };
    let s = &theme.edge;
    let k = zoom.max(s.note_min / s.note_size.max(1.0));
    let (size, w) = (s.note_size * k, s.note_width * k);
    let mid = line.mid().map(|v| v / dpr);
    let r = field(ctx, "edge-note-area", [mid[0] - w / 2.0, mid[1] - size * s.note_line / 2.0], s.note_color.0, size, s.note_weight, |ui| {
        ui.add_sized([w, size * s.note_line], bare(TextEdit::singleline(&mut e.text)).align(Align2::CENTER_CENTER).id(Id::unique("edge-note")))
    });
    focus_once(&r, &mut e.fresh);
    match ending(ctx, &r) {
        Ending::Keep => Outcome::Keep,
        Ending::Commit => Outcome::Done,
        Ending::Cancel => {
            e.text = e.was.clone().unwrap_or_default();
            Outcome::Done
        }
    }
}
