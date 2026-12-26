//! 正下方 5 颗悬浮工具（框选截图 · T 文字标注 · 荧光笔 · 画笔 · 橡皮擦）和荧光笔 / 画笔的样式面板（色点 + 粗细三档）。

use kb_scene::draw::{Prim, Rect};
use kb_theme::Theme;
use kb_ui::{Flags, Icon, Ui};

use super::*;

/// 底栏和样式面板的位置（屏幕像素）；窄了底栏整体按比例收小，不出书区。
pub(super) struct Dock {
    pub dock: Rect,
    pub cells: [Rect; DOCK_TOOLS],
    /// 样式面板：面板矩形、色点起点 [左, 中线 y]、粗细分段钮的矩形。
    pub pop: Rect,
    pub pop_dots: [f32; 2],
    pub pop_seg: Rect,
}

pub(super) fn place(ui: &Ui, theme: &Theme, d: f32, area: Rect) -> Dock {
    let r = &theme.ui.read;
    let [margin, _] = r.float_gap.map(|v| v * d);
    let btn = ui.size("toolbar_tool");
    let pad = theme.ui_style("page_pen", &[]).padding * d;
    let n = DOCK_TOOLS as f32;
    let full_w = pad + n * (btn[0] + pad);
    let fit = ((area[2] - area[0] - 2.0 * margin) / full_w).clamp(0.0, 1.0);
    let (btn, pad) = ([btn[0] * fit, btn[1] * fit], pad * fit);
    let (w, h) = (full_w * fit, btn[1] + pad * 2.0);
    let x = (area[0] + area[2] - w) / 2.0;
    let y = area[3] - h - theme.ui.page.bar_gap * d;
    let cells = std::array::from_fn(|k| {
        let cx = x + pad + k as f32 * (btn[0] + pad);
        [cx, y + pad, cx + btn[0], y + pad + btn[1]]
    });
    // 样式面板：在底栏正上方，不出书区。
    let [pw, ph, above] = r.pop.map(|v| v * d);
    let pw = pw.min((area[2] - area[0] - 2.0 * margin).max(0.0));
    let px = (x + w / 2.0 - pw / 2.0).clamp(area[0] + margin, (area[2] - pw - margin).max(area[0] + margin));
    let py = y - ph - above;
    let pop = [px, py, px + pw, py + ph];
    let [dot, gap, top] = r.pop_dot.map(|v| v * d);
    let row_w = PALETTE.len() as f32 * dot + (PALETTE.len() - 1) as f32 * gap;
    let [sw, sh, bottom] = r.pop_seg.map(|v| v * d);
    let sx = px + (pw - sw) / 2.0;
    let sy = py + ph - sh - bottom;
    Dock { dock: [x, y, x + w, y + h], cells, pop, pop_dots: [px + (pw - row_w) / 2.0, py + top + dot / 2.0], pop_seg: [sx, sy, sx + sw, sy + sh] }
}

impl Reading {
    /// 样式面板（开着时）：上行色点，下行细 / 中 / 粗；EPUB 重排模式无手绘笔工具，直接跳过。
    pub(super) fn draw_style_pop(&mut self, ui: &mut Ui, theme: &Theme, d: f32, k: &Dock) {
        if self.is_epub {
            return;
        }
        let Some(tool) = self.style_pop else { return };
        let r = &theme.ui.read;
        let (color, width) = if tool == ReadTool::Highlighter { (&self.hl_color, self.hl_width) } else { (&self.pen_color, self.pen_width) };
        self.style_pop_rect = Some(k.pop);
        ui.surface(id("style_pop"), k.pop, "page_pen");
        dots::row(ui, theme, d, id("pop_color"), k.pop_dots, r.pop_dot[0] * d, r.pop_dot[1] * d, color);
        ui.segmented(id("pop_width"), k.pop_seg, &WIDTHS.map(|(label, _)| label), width);
    }

    /// 底栏：PDF 5 颗工具（荧光笔、画笔的图标带当前颜色）；EPUB 无可用自由手绘工具，直接收起不画空底栏。
    pub(super) fn draw_dock(&mut self, ui: &mut Ui, theme: &Theme, d: f32, k: &Dock) {
        if self.is_epub {
            return;
        }
        let r = &theme.ui.read;
        let (hl_rgba, pen_rgba) = (palette_rgba(theme, &self.hl_color, r.mark), palette_rgba(theme, &self.pen_color, r.mark));
        ui.surface(id("dock"), k.dock, "page_pen");
        let is_on = |t: ReadTool| Flags { selected: self.tool == t, disabled: false };
        let crop_flags = Flags { selected: !self.is_epub && self.tool == ReadTool::Crop, disabled: self.is_epub };
        ui.icon_button_as(id("tool_crop"), k.cells[0], Icon::Frame, "toolbar_tool", crop_flags);
        ui.tool_button(id("tool_text"), k.cells[1], Icon::Text, "toolbar_tool", "toolbar_tint", is_on(ReadTool::TextNote));
        let hc = k.cells[2];
        let (hx, hy) = ((hc[0] + hc[2]) / 2.0, (hc[1] + hc[3]) / 2.0);
        let [hdx, hdy, hw] = r.hl_icon;
        let hl_icon = vec![Prim::Line { points: vec![[hx - hdx * d, hy + hdy * d], [hx + hdx * d, hy - hdy * d]], color: hl_rgba.alpha(r.hl_alpha[1]), width: hw * d }];
        ui.stroke_button(id("tool_hl"), hc, "toolbar_tool", hl_icon, is_on(ReadTool::Highlighter));
        let pc = k.cells[3];
        let (px, py) = ((pc[0] + pc[2]) / 2.0, (pc[1] + pc[3]) / 2.0);
        let [dx0, dx1, dy, pw] = r.pen_icon;
        let pen_icon = vec![Prim::Line {
            points: vec![[px - dx0 * d, py + dy * d], [px - dx1 * d, py - dy * d], [px + dx1 * d, py + dy * d], [px + dx0 * d, py - dy * d]],
            color: pen_rgba.0,
            width: pw * d,
        }];
        ui.stroke_button(id("tool_pen"), pc, "toolbar_tool", pen_icon, is_on(ReadTool::Pen));
        ui.icon_button_as(id("tool_eraser"), k.cells[4], Icon::Eraser, "toolbar_tool", is_on(ReadTool::Eraser));
    }
}
