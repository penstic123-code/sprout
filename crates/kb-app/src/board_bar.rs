//! 白板右上角的状态句，聚焦时下面多一行：返回、层数、关系筛选；右下角一枚"新建便签"小圆钮（`sticky_rect` 一处定位，以后底部工具条做好由它接手）。
//! 树状图、聚焦的按钮已经搬进浮条"⋯"（board_act.rs）。只摆控件、把点了什么变成意图；聚焦的状态归白板页面（board_page.rs），这里每帧只读（`Tools`），不存当前空间。
//! 搜索不在这里：导航上的放大镜叫出整窗浮层（search_overlay.rs）。

use kb_scene::draw::Rect;
use kb_theme::Theme;
use kb_ui::{Event, Flags, Icon, Ui, id::Id as UiId};

use crate::{board_status::Status, spotlight::{FILTERS, Spotlight}};

/// 状态句显示多久。
const NOTICE_SHOWN: std::time::Duration = std::time::Duration::from_secs(12);

pub enum Intent {
    /// 新建便签钮（和快捷键 N 同一件事）。
    Sticky,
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
    /// 一句安静的状态（例如数据库重建后"白板位置已丢失"）和显示开始的时刻；过一会儿自己消失。
    pub notice: Option<(String, std::time::Instant)>,
    /// 右上缩放百分比、左下张数（board_status.rs）。
    pub status: Status,
}

fn id(name: &str) -> UiId {
    UiId::new("board_bar").part(name)
}

/// 新建便签钮的位置：白板露出来的那块（area）的右下角里面，离角 `[ui.sticky_btn]` 的 padding。放哪只在这一处定（底部工具条做好后改这里）。
fn sticky_rect(theme: &Theme, area: Rect, d: f32) -> Rect {
    let st = theme.ui_style("sticky_btn", &[]);
    let (off, [w, h]) = (st.padding * d, st.size.map(|v| v * d));
    [area[2] - off - w, area[3] - off - h, area[2] - off, area[3] - off]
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
        // 状态句和聚焦那一行：右上角一块 w 宽的空。
        let frame = [right - w, top, right, top + h];
        let sticky = sticky_rect(theme, area, d);
        ui.icon_button_as(id("sticky"), sticky, Icon::Sticky, "sticky_btn", Flags::default());
        ui.claim(sticky);
        if let Some((text, since)) = &self.notice {
            if since.elapsed() < NOTICE_SHOWN {
                ui.label([frame[0], frame[3] + gap / 2.0, frame[2], frame[3] + gap / 2.0 + h], text, "input_hint");
            } else {
                self.notice = None;
            }
        }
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
            ui.menu(id("filter"), menu, &names, Some(t.spot.filter), false);
            ui.claim(row);
        }
    }

    /// 这一帧的控件事件 → 意图。
    pub fn handle(&self, events: &[Event]) -> Vec<Intent> {
        events
            .iter()
            .filter_map(|e| match *e {
                Event::Clicked(i) if i == id("sticky") => Some(Intent::Sticky),
                Event::Clicked(i) if i == id("back") => Some(Intent::Back),
                Event::Picked(i, n) if i == id("depth") => Some(Intent::Depth(n + 1)),
                Event::Picked(i, n) if i == id("filter") => Some(Intent::Filter(n)),
                _ => None,
            })
            .collect()
    }
}
