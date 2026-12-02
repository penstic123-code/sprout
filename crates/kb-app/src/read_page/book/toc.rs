//! 阅读目录抽屉：PDF 内嵌的目录树；没有书签就列摘录所在的页。

use kb_reader::OutlineItem;
use kb_scene::draw::Rect;
use kb_theme::ReadRule;
use kb_ui::{Flags, Ui};

use super::*;

/// 抽屉在书区 area 里：左缘留空、顶在顶栏下、底离窗底；窗口矮了也留得下标题加一行，且不出窗口。
pub(super) fn place(r: &ReadRule, d: f32, area: Rect, top_bar_h: f32, win_h: f32, row_h: f32) -> Rect {
    let [w, _, left, top, bottom, pad] = r.toc.map(|v| v * d);
    // toc[1] 是占书区宽的比，不乘 d。
    let w = w.min((area[2] - area[0]) * r.toc[1]);
    let (x, y) = (area[0] + left, top_bar_h + top);
    let floor = y + pad * 2.0 + row_h * 2.0;
    [x, y, x + w, (win_h - bottom).max(floor).min(win_h.max(y))]
}

impl Reading {
    pub(super) fn draw_toc(&mut self, ui: &mut Ui, r: &ReadRule, d: f32, tr: Rect, outline: &[OutlineItem], marks: &[Mark]) {
        self.toc_rect = Some(tr);
        ui.surface(id("toc_panel"), tr, "chat_target_list");
        let pad = r.toc[5] * d;
        let row_h = ui.size("list_item")[1];
        ui.label([tr[0] + pad, tr[1] + pad, tr[2] - pad, tr[1] + pad + row_h], "目录", "search_group");
        let list_r = [tr[0] + pad / 2.0, tr[1] + pad + row_h, tr[2] - pad / 2.0, tr[3] - pad];
        if !outline.is_empty() {
            ui.scroll(id("toc_scroll"), list_r, outline.len() as f32 * row_h, |ui, top| {
                for (i, item) in outline.iter().enumerate() {
                    let y = list_r[1] + i as f32 * row_h - top;
                    if y + row_h < list_r[1] || y > list_r[3] {
                        continue;
                    }
                    let indent = "  ".repeat(usize::from(item.depth.min(4)));
                    let label = format!("{indent}{}  p.{}", item.title, item.page + 1);
                    ui.button_as(id("toc_item").child(i), [list_r[0], y, list_r[2], y + row_h], None, &label, "list_item", Flags::default());
                }
            });
        } else if !marks.is_empty() {
            ui.scroll(id("toc_scroll"), list_r, marks.len() as f32 * row_h, |ui, top| {
                for (i, m) in marks.iter().enumerate() {
                    let y = list_r[1] + i as f32 * row_h - top;
                    if y + row_h < list_r[1] || y > list_r[3] {
                        continue;
                    }
                    let label = format!("摘录 · 第 {} 页", m.page + 1);
                    ui.button_as(id("toc_mark").child(i), [list_r[0], y, list_r[2], y + row_h], None, &label, "list_item", Flags::default());
                }
            });
        } else {
            ui.label([list_r[0] + pad / 2.0, list_r[1] + pad, list_r[2] - pad / 2.0, list_r[1] + pad + row_h], "该 PDF 未内嵌目录", "input_hint");
        }
    }
}
