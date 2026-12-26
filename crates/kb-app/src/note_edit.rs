//! 线上的批注输入框：egui 输入框盖在线的中点上（衬底由白板铺），跟着平移缩放走，照卡片编辑（edit.rs）的做法。
//! 只管"画输入框、改缓冲区、说写完没有"；保存（connect 带 note，空 = 清掉）由调用方做。

use egui::Align2;
use kb_scene::{edge_hit::EdgeKey, Board};
use kb_theme::Theme;

use crate::egui_layer::{field, Ending, LineEdit};

pub struct NoteEdit {
    pub key: EdgeKey,
    /// 缓冲区；原文（`line.was`）是开始时线上的说明，空 = 线上本来没有。
    pub line: LineEdit,
}

impl NoteEdit {
    pub fn new(key: EdgeKey, was: Option<String>) -> Self {
        Self { key, line: LineEdit::new(was.unwrap_or_default()) }
    }

    /// 要存的说明；没改就是 None。空串 = 清掉。
    pub fn changed(&self) -> Option<String> {
        let now = self.line.text.trim();
        (now != self.line.was).then(|| now.to_string())
    }
}

/// 回车、Tab、Esc 是写完（egui_layer::ending）；按到输入框外面由白板收口（edit_press.rs）。at 记下这一帧输入框画在哪（egui 的点），按在里面归它。
/// 线不在这一帧画出来的线里（滚出视野、被删）就不显示、at 留空（按哪都算外面），缓冲区留着。zoom 是白板此刻的缩放，dpr 换物理像素。
/// 字号和白板铺的衬底（edge.rs note）同一条规则：note_size 乘缩放，不另取下限。
pub fn show(ctx: &egui::Context, e: &mut NoteEdit, board: &Board, theme: &Theme, zoom: f32, dpr: f32, at: &mut Option<egui::Rect>) -> Ending {
    let Some(line) = board.hits().edges.lines.iter().find(|l| e.key.is(board.hits().edges.relation(l))) else { return Ending::Keep };
    let s = &theme.edge;
    let k = zoom.max(s.note_min / s.note_size.max(1.0));
    let (size, w) = (s.note_size * k, s.note_width * k);
    let mid = line.mid().map(|v| v / dpr);
    let r = field(ctx, "edge-note-area", [mid[0] - w / 2.0, mid[1] - size * s.note_line / 2.0], s.note_color.0, size, s.note_weight, |ui| {
        e.line.edit(ui, [w, size * s.note_line], "edge-note", |t| t.align(Align2::CENTER_CENTER))
    });
    *at = Some(r.rect);
    e.line.end(ctx, &r)
}
