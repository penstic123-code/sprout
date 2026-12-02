//! 书内搜索浮条（点放大镜呼出）：输入框（egui，field.rs）· 命中数 · 上一处 / 下一处 / 关。

use kb_scene::draw::Rect;
use kb_theme::ReadRule;
use kb_ui::{Flags, Icon, Ui};

use super::*;

/// 搜索条各件的位置。
pub(super) struct Bar {
    pub panel: Rect,
    pub input: Rect,
    pub count: Rect,
    pub prev: Rect,
    pub next: Rect,
    pub close: Rect,
}

/// 条在书区 area 里：右缘对齐 right、顶在 top；窄了收，但不出书区。
pub(super) fn place(r: &ReadRule, d: f32, area: Rect, right: f32, top: f32) -> Bar {
    let [w, w_min, h, left] = r.search.map(|v| v * d);
    let [btn, inset, gap] = r.search_btn.map(|v| v * d);
    let [count_w, count_gap] = r.search_count.map(|v| v * d);
    let [in_x, in_y, in_min] = r.search_input.map(|v| v * d);
    let w = w.min((area[2] - area[0] - 2.0 * left).max(w_min));
    let x = (right - w).max(area[0] + left);
    let panel = [x, top, x + w, top + h];
    let y = top + (h - btn) / 2.0;
    let close = [panel[2] - inset - btn, y, panel[2] - inset, y + btn];
    let next = [close[0] - gap - btn, y, close[0] - gap, y + btn];
    let prev = [next[0] - gap - btn, y, next[0] - gap, y + btn];
    let count = [prev[0] - count_gap - count_w, top, prev[0] - count_gap, top + h];
    let input = [panel[0] + in_x, top + in_y, (count[0] - count_gap).max(panel[0] + in_min), top + h - in_y];
    Bar { panel, input, count, prev, next, close }
}

impl Reading {
    pub(super) fn draw_search_bar(&mut self, ui: &mut Ui, b: &Bar) {
        self.search.panel_rect = Some(b.panel);
        self.search.input_rect = Some(b.input);
        ui.surface(id("search_bar"), b.panel, "page_pen");
        if self.search.query.is_empty() {
            ui.label(b.input, "书内搜索…", "input_hint");
        }
        let count = if self.search.hits.is_empty() {
            if self.search.query.trim().is_empty() { String::new() } else { "0".into() }
        } else {
            format!("{}/{}", self.search.index + 1, self.search.hits.len())
        };
        ui.label(b.count, &count, "read_pages");
        ui.icon_button_as(id("search_prev"), b.prev, Icon::ChevronUp, "toolbar_tool", Flags::default());
        ui.icon_button_as(id("search_next"), b.next, Icon::ChevronDown, "toolbar_tool", Flags::default());
        ui.icon_button_as(id("search_close"), b.close, Icon::Close, "toolbar_tool", Flags::default());
    }
}
