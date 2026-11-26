//! 白板上的两行安静的字（kb-ui 画）：右上缩放百分比，左下这一层的张数。只读状态，不可点，不登记命中表（指针照样给白板）。
//! 位置贴白板露出来那块的角：右上与面包屑同一行，左下在聊天收起后让开左下角的圆钮。外观 `[ui.board_zoom]` `[ui.board_count]`。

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
    /// zoom：白板缩放（1.0 = 100%）；count：这一层的卡数；area：白板露出来的那块；left：左下字的左边界（聊天收起时在圆钮右边，layers.rs 定）。
    pub fn frame(&mut self, ui: &mut Ui, theme: &Theme, zoom: f64, count: usize, area: Rect, left: f32, d: f32) {
        let bar = theme.ui_style("board_bar", &[]);
        let zs = theme.ui_style("board_zoom", &[]);
        let text = format!("{}%", (zoom * 100.0).round());
        let w = (self.measure.width(&text, font_of(&zs.title, &theme.global.font), zs.title.size, zs.title.weight, zs.title.tracking) * d).ceil();
        // 和面包屑同一行：离顶 = 面包屑那一行的顶。
        let (h, top) = (zs.size[1] * d, area[1] + bar.padding * d + (bar.size[1] * d - zs.size[1] * d) / 2.0);
        // label 的字左右各留 padding：框宽 = 字宽 + 两份，右边贴白板那块的边。
        let pad = zs.padding * d;
        ui.label([area[2] - w - 2.0 * pad, top, area[2], top + h], &text, "board_zoom");
        let cs = theme.ui_style("board_count", &[]);
        let ch = cs.size[1] * d;
        let bottom = area[3] - cs.padding * d;
        ui.label([left, bottom - ch, area[2], bottom], &format!("{count} 张"), "board_count");
    }
}

/// 这一层的卡数：根空间是没有上层的实例，进了框是那个框的子项（path 的最后一个）。
pub fn count(snap: &Snapshot, path: &[Id]) -> usize {
    let parent = path.last().copied();
    snap.instances.iter().filter(|i| i.parent == parent).count()
}
