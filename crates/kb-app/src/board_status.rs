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
    /// 张数：按（快照版本，父级）记住，不每帧扫一遍实例。
    count: Option<(u64, Option<Id>, usize)>,
}

impl Status {
    /// zoom：白板缩放（1.0 = 100%）；path：进了哪些框（这一层的张数）；area：白板露出来的那块；left：左下字的左边界（聊天收起时在圆钮右边，layers.rs 定）。
    pub fn frame(&mut self, ui: &mut Ui, theme: &Theme, snap: &Snapshot, path: &[Id], zoom: f64, area: Rect, left: f32, d: f32) {
        let parent = path.last().copied();
        let count = match self.count {
            Some((rev, at, n)) if rev == snap.rev && at == parent => n,
            _ => {
                let n = children_count(snap, parent);
                self.count = Some((snap.rev, parent, n));
                n
            }
        };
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

/// 父级是 parent 的实例有几张（None = 根空间）：这一层的卡数，工具条上"区域名 · n 张"也数它。扫一遍实例，调用方按快照版本缓存。
pub fn children_count(snap: &Snapshot, parent: Option<Id>) -> usize {
    snap.instances.iter().filter(|i| i.parent == parent).count()
}
