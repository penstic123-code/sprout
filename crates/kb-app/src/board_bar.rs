//! 白板右上角，聚焦时有一行：返回、层数、关系筛选（新建便签在底部工具条，toolbar.rs）。状态句不在这里，是全局的（notice.rs）。
//! 树状图、聚焦的按钮已经搬进浮条"⋯"（board_act.rs）。只摆控件、把点了什么变成意图；聚焦的状态归白板页面（board_page.rs），这里每帧只读（`Tools`），不存当前空间。
//! 搜索不在这里：导航上的放大镜叫出整窗浮层（search_overlay.rs）。

use kb_scene::draw::Rect;
use kb_theme::Theme;
use kb_ui::{Event, Flags, Icon, Ui, id::Id as UiId};

use crate::{board_status::Status, spotlight::{FILTERS, Spotlight}};

pub enum Intent {
    Back,
    Depth(usize),
    Filter(usize),
}

/// 工具条这一帧画什么：状态都归白板页面，工具条只读。
pub struct Tools<'a> {
    pub spot: &'a Spotlight,
}

#[derive(Default)]
pub struct Bar {
    /// 右上缩放百分比、左下张数（board_status.rs）。
    pub status: Status,
    /// 右上"白板 | 目录"钮的悬停名字签量字用（board_list::switch）。
    pub measure: crate::measure::Measure,
}

fn id(name: &str) -> UiId {
    UiId::new("board_bar").part(name)
}

impl Bar {
    /// 摆控件，占的地方登记进命中表（压着的白板拿不到指针）。
    /// area：白板露出来的那块（layers.rs `board_area`），工具条贴它的右上角。
    pub fn frame(&mut self, ui: &mut Ui, theme: &Theme, area: Rect, d: f32, t: &Tools) {
        let bar = theme.ui_style("board_bar", &[]);
        let (gap, [w, h]) = (bar.padding * d, [bar.size[0] * d, bar.size[1] * d]);
        // ui.size 已经是物理像素，不再乘 dpr。
        let btn = ui.size("icon_button");
        let (right, top) = (area[2] - gap, area[1] + gap);
        // 聚焦那一行：右上角一块 w 宽的空。
        let frame = [right - w, top, right, top + h];
        let active = t.spot.active();
        let below = frame[3] + gap;
        if active {
            // 返回、层数（1 / 2）、关系筛选，排在按钮下面一行。
            let row = [frame[0], below, right, below + btn[1]];
            let back = [row[0], row[1], row[0] + btn[0], row[3]];
            ui.icon_button(id("back"), back, Icon::ChevronLeft, Flags::default());
            let tabs = [back[2] + gap, row[1], back[2] + gap + btn[0] * 2.0, row[3]];
            ui.segmented(id("depth"), tabs, &["1", "2"], t.spot.depth.saturating_sub(1));
            let menu = [tabs[2] + gap, row[1], row[2], row[3]];
            let names: Vec<&str> = FILTERS.iter().map(|(n, _)| *n).collect();
            ui.menu(id("filter"), menu, area, &names, Some(t.spot.filter), false);
            ui.claim(row);
        }
    }

    /// 这一帧的控件事件 → 意图。
    pub fn handle(&self, events: &[Event]) -> Vec<Intent> {
        events
            .iter()
            .filter_map(|e| match *e {
                Event::Clicked(i) if i == id("back") => Some(Intent::Back),
                Event::Picked(i, n) if i == id("depth") => Some(Intent::Depth(n + 1)),
                Event::Picked(i, n) if i == id("filter") => Some(Intent::Filter(n)),
                _ => None,
            })
            .collect()
    }
}
