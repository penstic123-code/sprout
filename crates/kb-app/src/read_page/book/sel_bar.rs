//! 选区正上方浮出的 MarginNote 动作条：[●黄 ●绿 ●蓝 ●粉 ●紫] [摘] [注]。

use kb_scene::draw::Rect;
use kb_theme::Theme;
use kb_ui::{Flags, Icon, Ui};

use super::*;
use crate::page_head;

/// 动作条各件的位置（屏幕像素）；窄了整体按 `fit` 收小，不出书区。
pub(super) struct Bar {
    pub bar: Rect,
    /// 第一个色点的 [左, 中线 y]、点径、点距。
    pub dots: ([f32; 2], f32, f32),
    pub take: Rect,
    pub note: Rect,
}

/// 选区外接框 bb（屏幕）上方放条；上面放不下（挨着顶栏）就放到下方，再不够也不出顶栏和窗底。
pub(super) fn place(theme: &Theme, d: f32, lay: &Lay, bb: Rect, win_h: f32) -> Bar {
    let r = &theme.ui.read;
    let area = lay.area;
    let [dot, dot_gap, group] = r.bar_dot.map(|v| v * d);
    let [act_w, act_h, act_gap, pad] = r.bar_act.map(|v| v * d);
    let [off, below] = r.bar_off.map(|v| v * d);
    let [margin, margin_y] = r.float_gap.map(|v| v * d);
    let n = PALETTE.len() as f32;
    let full_w = pad * 2.0 + n * dot + (n - 1.0) * dot_gap + group + act_w * 2.0 + act_gap;
    let fit = ((area[2] - area[0] - 2.0 * margin) / full_w).clamp(0.0, 1.0);
    let [dot, dot_gap, group, act_w, act_h, act_gap, pad] = [dot, dot_gap, group, act_w, act_h, act_gap, pad].map(|v| v * fit);
    let (w, h) = (full_w * fit, act_h + pad * 2.0);
    let cx = (bb[0] + bb[2]) / 2.0;
    let x = (cx - w / 2.0).clamp(area[0] + margin, (area[2] - w - margin).max(area[0] + margin));
    let above = bb[1] - h - off;
    let top_min = lay.top_bar_h + margin_y;
    let y = if above >= top_min { above } else { (bb[3] + off).min(win_h - h - below) }.max(top_min);
    let cy = y + h / 2.0;
    let x0 = x + pad;
    let after = x0 + n * dot + (n - 1.0) * dot_gap + group;
    let take = [after, cy - act_h / 2.0, after + act_w, cy + act_h / 2.0];
    let note = [take[2] + act_gap, take[1], take[2] + act_gap + act_w, take[3]];
    Bar { bar: [x, y, x + w, y + h], dots: ([x0, cy], dot, dot_gap), take, note }
}

impl Reading {
    pub(super) fn draw_sel_bar(&mut self, ui: &mut Ui, theme: &Theme, d: f32, b: &Bar) {
        self.bar_rect = Some(b.bar);
        ui.surface(id("sel_bar"), b.bar, "page_pen");
        let (at, dot, gap) = b.dots;
        dots::row(ui, theme, d, id("sel_color"), at, dot, gap, &self.excerpt_color);
        ui.icon_button_as(id("take"), b.take, Icon::Quote, "square_button", Flags::default());
        ui.icon_button_as(id("note"), b.note, Icon::Pencil, "square_button", Flags::default());
        // 两颗只有图标，停一会儿在钮上方出名字（同工具条的名字签）。
        for (k, (rect, name)) in [(b.take, &theme.ui.read.take), (b.note, &theme.ui.read.note)].into_iter().enumerate() {
            page_head::tag_above(ui, theme, id("act_tag").child(k), rect, name, &mut self.measure);
        }
    }
}
