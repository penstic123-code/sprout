//! 白板上的一行安静的字（kb-ui 画）：右上缩放百分比。离开 100% 才淡入，点一下回到 100%（board_input.rs `reset_zoom`）。
//! 位置贴白板露出来那块的右上角，与位置栏同一行。外观 `[ui.board_zoom]`，100% 时 `[ui.board_zoom_disabled]` 把它淡掉。

use kb_domain::{Id, Snapshot};
use kb_scene::draw::Rect;
use kb_theme::Theme;
use kb_ui::{Flags, Measure as _, Ui, font_of};

use crate::measure::Measure;

/// 点缩放百分比（回到 100%）发出的事件 id。
pub fn zoom_id() -> kb_ui::Id {
    kb_ui::Id::new("board_zoom")
}

#[derive(Default)]
pub struct Status {
    measure: Measure,
}

impl Status {
    /// zoom：白板缩放（1.0 = 100%）；area：白板露出来的那块。正好 100% 时淡出且点不了（部件 `board_zoom_disabled`），不是 100% 才淡入、可点回 100%。
    pub fn frame(&mut self, ui: &mut Ui, theme: &Theme, _snap: &Snapshot, _path: &[Id], zoom: f64, area: Rect, _left: f32, d: f32) {
        let bar = theme.ui_style("board_bar", &[]);
        let zs = theme.ui_style("board_zoom", &[]);
        let percent = (zoom * 100.0).round();
        let text = format!("{percent}%");
        let w = (self.measure.width(&text, font_of(&zs.title, &theme.global.font), zs.title.size, zs.title.weight, zs.title.tracking) * d).ceil();
        // 和位置栏同一行：离顶 = 位置栏那一行的顶。
        let (h, top) = (zs.size[1] * d, area[1] + bar.padding * d + (bar.size[1] * d - zs.size[1] * d) / 2.0);
        // 字左右各留 padding：框宽 = 字宽 + 两份，右边贴白板那块的边。
        let pad = zs.padding * d;
        let rect = [area[2] - w - 2.0 * pad, top, area[2], top + h];
        let at_100 = percent == 100.0;
        ui.button_as(zoom_id(), rect, None, &text, "board_zoom", Flags { selected: false, disabled: at_100 });
        if !at_100 {
            let tag = ui.size("toolbar_tag")[1];
            ui.hover_tag(zoom_id(), rect, [(rect[0] + rect[2]) / 2.0, rect[3] + tag], theme.toolbar.tag("zoom_reset"), "toolbar_tag", &mut self.measure);
        }
    }
}
