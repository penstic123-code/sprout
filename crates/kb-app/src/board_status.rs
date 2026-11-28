//! 白板上的一行安静的字（kb-ui 画）：右上缩放百分比。只读状态，不可点，不登记命中表（指针照样给白板）。
//! 位置贴白板露出来那块的右上角，与面包屑同一行。外观 `[ui.board_zoom]`。

use kb_domain::{Id, Snapshot};
use kb_scene::draw::Rect;
use kb_theme::Theme;
use kb_ui::{Measure as _, Ui, font_of};

use crate::measure::Measure;

#[derive(Default)]
pub struct Status {
    measure: Measure,
}

impl Status {
    /// zoom：白板缩放（1.0 = 100%）；area：白板露出来的那块。
    pub fn frame(&mut self, ui: &mut Ui, theme: &Theme, _snap: &Snapshot, _path: &[Id], zoom: f64, area: Rect, _left: f32, d: f32) {
        let bar = theme.ui_style("board_bar", &[]);
        let zs = theme.ui_style("board_zoom", &[]);
        let text = format!("{}%", (zoom * 100.0).round());
        let w = (self.measure.width(&text, font_of(&zs.title, &theme.global.font), zs.title.size, zs.title.weight, zs.title.tracking) * d).ceil();
        // 和面包屑同一行：离顶 = 面包屑那一行的顶。
        let (h, top) = (zs.size[1] * d, area[1] + bar.padding * d + (bar.size[1] * d - zs.size[1] * d) / 2.0);
        // label 的字左右各留 padding：框宽 = 字宽 + 两份，右边贴白板那块的边。
        let pad = zs.padding * d;
        ui.label([area[2] - w - 2.0 * pad, top, area[2], top + h], &text, "board_zoom");
    }
}
