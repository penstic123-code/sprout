//! 选区工具条。上排预览高亮色，末格展开与白板共用的自选色板。

use kb_scene::draw::{Prim, Rect};
use kb_theme::Theme;
use kb_ui::{Cursor, Flags, Palette, Ui};

use super::*;

pub(super) const COLORS: [&str; 7] = ["coral", "sun", "lime", "green", "teal", "sky", "violet"];

fn picker(cols: usize, hsv: [f32; 3]) -> Palette<'static> {
    Palette { cells: &[], cols, recent: &[], selected: None, custom: Some(hsv) }
}

/// 动作条各件的位置（屏幕像素）；上排选色，下排操作。很窄时操作按两列排。
pub(super) struct Bar {
    pub bar: Rect,
    pub colors: Rect,
    pub custom: Option<([f32; 2], usize)>,
    pub take: Rect,
    pub note: Rect,
    pub card: Rect,
    pub copy: Rect,
}

/// 选区外接框 bb（屏幕）上方放条；上面放不下（挨着顶栏）就放到下方，再不够也不出顶栏和窗底。
pub(super) fn place(ui: &mut Ui, theme: &Theme, d: f32, lay: &Lay, bb: Rect, win_h: f32, open: bool) -> Bar {
    let r = &theme.ui.read;
    let area = lay.area;
    let [dot, dot_gap, _] = r.bar_dot.map(|v| v * d);
    let [min_w, act_h, gap, pad] = r.bar_act.map(|v| v * d);
    let [off, below] = r.bar_off.map(|v| v * d);
    let [margin, margin_y] = r.float_gap.map(|v| v * d);
    let n = (COLORS.len() + 1) as f32;
    let dot_w = n * dot + (n - 1.0) * dot_gap;
    let widest = [r.take.as_str(), r.note.as_str(), r.card.as_str(), "复制"].into_iter()
        .map(|name| ui.text_width("square_button", name)).fold(0.0, f32::max);
    let act_w = (widest + theme.ui_style("square_button", &[]).padding * d * 2.0 + gap).ceil().max(min_w);
    let available = (area[2] - area[0] - 2.0 * (margin + pad)).max(0.0);
    let cols = if available >= act_w * 4.0 + gap * 3.0 { 4 } else { 2 };
    let rows = 4 / cols;
    let inner = (cols as f32 * (act_w + gap) - gap).max(dot_w).min(available);
    let w = inner + pad * 2.0;
    let mut pick_cols = COLORS.len();
    while pick_cols > 1 && ui.palette_size(&picker(pick_cols, [0.; 3]))[0] > inner { pick_cols -= 1; }
    let [pw, ph] = ui.palette_size(&picker(pick_cols, [0.; 3]));
    let extra = if open { ph + gap } else { 0.0 };
    let h = pad * 2.0 + dot + extra + rows as f32 * (gap + act_h);
    let cx = (bb[0] + bb[2]) / 2.0;
    let x = (cx - w / 2.0).clamp(area[0] + margin, (area[2] - w - margin).max(area[0] + margin));
    // 先按完全展开的尺寸选边，点开色板时两排按钮都留在原处。
    let top_min = lay.top_bar_h + margin_y;
    let base = h - extra;
    let above = bb[1] - off - top_min;
    let under = win_h - below - bb[3] - off;
    let up = above >= base + ph + gap || above > under;
    let y = if up { bb[1] - off - h } else { bb[3] + off }
        .clamp(top_min, (win_h - below - h).max(top_min));
    let controls_y = y + if up { extra } else { 0.0 };
    let colors = [x + pad, controls_y + pad, x + w - pad, controls_y + pad + dot];
    let picker_y = if up { y + pad } else { y + base - pad + gap };
    let custom = open.then_some(([x + (w - pw) / 2.0, picker_y], pick_cols));
    let col_w = ((inner + gap) / cols as f32 - gap).max(0.0);
    let button = |i: usize| {
        let left = x + pad + (i % cols) as f32 * (col_w + gap);
        let top = controls_y + pad + dot + gap + (i / cols) as f32 * (act_h + gap);
        [left, top, left + col_w, top + act_h]
    };
    Bar { bar: [x, y, x + w, y + h], colors, custom, take: button(0), note: button(1), card: button(2), copy: button(3) }
}

impl Reading {
    pub(super) fn draw_sel_bar(&mut self, ui: &mut Ui, theme: &Theme, d: f32, b: &Bar) {
        self.bar_rect = Some(b.bar);
        ui.surface(id("sel_bar"), b.bar, "page_pen");
        let r = &theme.ui.read;
        let gap = r.bar_dot[1] * d;
        let step = (b.colors[2] - b.colors[0] + gap) / (COLORS.len() + 1) as f32;
        let cell = |k: usize| {
            let x = b.colors[0] + k as f32 * step;
            [x, b.colors[1], x + (step - gap).max(0.0), b.colors[3]]
        };
        let cropped = self.sel.as_ref().is_some_and(|s| s.cropped);
        let alpha = if cropped { r.mark_box[0] } else { r.sel_alpha };
        let [off, width] = r.ring.map(|v| v * d);
        let ink = theme.ui_style("button", &[]).title.color.0;
        for (k, name) in COLORS.iter().enumerate() {
            let rect = cell(k);
            let grow = ui.hit(id("sel_color").child(k), rect, "color_dot", Flags::default(), Cursor::Hand).padding * d;
            let drawn = kb_ui::geom::inset(rect, -grow);
            let col = palette_rgba(theme, name, r.mark);
            let radius = (theme.ui_style("palette_cell", &[]).radius * d).min((rect[3] - rect[1]) / 2.0);
            ui.prims([Prim::Fill { rect: drawn, radius, corner: 1.0, color: col.alpha(alpha) },
                Prim::Line { points: vec![[rect[0] + radius, rect[3] - off], [rect[2] - radius, rect[3] - off]], color: col.alpha(r.mark_line[1]), width }]);
            if self.excerpt_color == *name {
                let mut ring = Vec::new();
                kb_scene::pencil::ring(&mut ring, kb_ui::geom::inset(rect, -off), radius + off, 1.0, ink, width);
                ui.prims(ring);
            }
        }
        let more = cell(COLORS.len());
        ui.hue_button(id("more_colors"), more, "float_cap", Flags { selected: self.palette_open, disabled: false });
        if self.excerpt_color.starts_with('#') {
            let col = palette_rgba(theme, &self.excerpt_color, r.mark);
            ui.prims([Prim::Fill { rect: kb_ui::geom::inset(more, off), radius: off, corner: 1.0, color: col.0 }]);
        }
        if let Some((origin, cols)) = b.custom {
            let [red, green, blue, _] = palette_rgba(theme, &self.excerpt_color, r.mark).0;
            let hsv = *self.excerpt_hsv.get_or_insert_with(|| kb_ui::rgb_hsv([red, green, blue]));
            ui.palette(id("excerpt_palette"), origin, &picker(cols, hsv));
        }
        crate::page_head::tag_above(ui, theme, id("more_tag"), more, b.bar, "自选颜色", &mut self.measure);
        let copy_hint = if self.sel.as_ref().is_some_and(|s| s.cropped) { "复制图片，不建卡" } else { "复制文字，不建卡" };
        for (k, (key, rect, name, hint)) in [
            ("take", b.take, theme.ui.read.take.as_str(), "把选区摘到白板"),
            ("note", b.note, theme.ui.read.note.as_str(), "摘录并打开笔记"),
            ("card", b.card, theme.ui.read.card.as_str(), "摘录并加入复习"),
            ("copy", b.copy, "复制", copy_hint),
        ].into_iter().enumerate() {
            ui.button_as(id(key), rect, None, name, "square_button", Flags::default());
            crate::page_head::tag_above(ui, theme, id("act_tag").child(k), rect, b.bar, hint, &mut self.measure);
        }
    }
}
