//! 面包屑（kb-ui 画，白板露出来那块的左上角：导航条下面、聊天面板右边）：从"首页"起，进了哪些框，一行小字，层级之间一枚 › 箭头。
//! 只摆控件、把点了哪一层变成意图；路径在 camera.rs。根空间里也画（只有"首页"一格，是当前层）。
//! 纯文字，没有框、没有底：上面几层是 `[ui.crumb]`（淡、可点），当前层是 `[ui.crumb_current]`（大一档、墨色）；
//! 箭头是 `[ui.crumb_arrow]`；离窗口边、行高跟 `[ui.board_bar]`。

use kb_domain::{Id, Snapshot};
use kb_theme::Theme;
use kb_ui::{Event, Flags, Icon, Measure as _, Ui, font_of, id::Id as UiId};

use crate::measure::Measure;

#[derive(Default)]
pub struct Crumbs {
    measure: Measure,
    /// 每层的名字：按（快照版本，路径）记住，不每帧拼一遍。
    names: Vec<String>,
    key: (u64, Vec<Id>),
}

/// 第一格的字：根空间之上的"首页"。
const HOME: &str = "首页";

fn id(level: usize) -> UiId {
    UiId::new("crumbs").child(level)
}

fn home_id() -> UiId {
    UiId::new("crumbs").part("home")
}

fn list_id() -> UiId {
    UiId::new("crumbs").part("list")
}

impl Crumbs {
    /// path：进了哪些框（名字按 `names` 取，换了快照或路径才重取）；area：白板露出来的那块（layers.rs `board_area`，物理像素），贴它的左上角。每格登记进命中表。
    pub fn frame(&mut self, ui: &mut Ui, theme: &Theme, snap: &Snapshot, path: &[Id], area: kb_scene::draw::Rect, d: f32) {
        if self.key.0 != snap.rev || self.key.1 != path {
            self.names = names(snap, path);
            self.key = (snap.rev, path.to_vec());
        }
        let Self { measure, names, .. } = self;
        let bar = theme.ui_style("board_bar", &[]);
        let arrow = ui.size("crumb_arrow");
        let mut x = area[0] + bar.padding * d;
        // 第 0 格是"首页"，后面是 names（第 k 格是 names 的第 k - 1 层）。相邻两层同名（白板里放着同名的框）只留深的那一格，点它到深的那层。
        let mut cells: Vec<(&str, UiId)> = Vec::new();
        for (k, name) in std::iter::once(HOME).chain(names.iter().map(String::as_str)).enumerate() {
            let cid = if k == 0 { home_id() } else { id(k - 1) };
            match cells.last_mut() {
                Some(prev) if prev.0 == name => *prev = (name, cid),
                _ => cells.push((name, cid)),
            }
        }
        let last = cells.len() - 1;
        for (k, &(name, cid)) in cells.iter().enumerate() {
            let (name, fade) = theme.shown_title(name);
            let part = if k == last { "crumb_current" } else { "crumb" };
            let s = theme.ui_style(part, &[]);
            let h = s.size[1] * d;
            let top = area[1] + bar.padding * d + (bar.size[1] * d - h) / 2.0;
            if k > 0 {
                let pad = theme.ui_style("crumb", &[]).padding * d;
                ui.icon_as([x + pad, top, x + pad + arrow[0], top + h], Icon::ChevronRight, "crumb_arrow");
                x += pad * 2.0 + arrow[0];
            }
            // 向上取整到整像素：刚好卡着量出来的宽，小数舍入后一行放不下会被折掉（缩放 1.5 时"首页"只剩"首"）。
            let w = (measure.width(name, font_of(&s.title, &theme.global.font), s.title.size, s.title.weight, s.title.tracking) * d).ceil() + s.padding * d * 2.0;
            let cell = [x, top, x + w, top + h];
            if k == last {
                ui.label_faded(cell, name, part, fade);
            } else {
                ui.button_faded(cid, cell, None, name, part, Flags::default(), fade);
            }
            ui.claim(cell);
            x = cell[2];
        }
        // 目录页（list_page/）的入口：路径右端一枚小圆钮，整个白板上只有这一个入口。
        let btn = ui.size("icon_button");
        let left = x + theme.ui_style("crumb", &[]).padding * d;
        let top = area[1] + bar.padding * d + (bar.size[1] * d - btn[1]) / 2.0;
        ui.icon_button(list_id(), [left, top, left + btn[0], top + btn[1]], Icon::Rows, Flags::default());
    }

    /// 点了目录页的入口钮。
    pub fn list_clicked(&self, events: &[Event]) -> bool {
        events.iter().any(|e| matches!(e, Event::Clicked(i) if *i == list_id()))
    }

    /// 点了哪一层（0 = 根空间）；当前层不是按钮。
    pub fn handle(&self, events: &[Event], depth: usize) -> Option<usize> {
        events.iter().find_map(|e| match *e {
            Event::Clicked(i) if i == home_id() => Some(0),
            Event::Clicked(i) => (0..depth).find(|&level| i == id(level)),
            _ => None,
        })
    }
}

/// 面包屑每层的名字：根空间（路上第一个框所在区域的名字）、再是路上每个框的标题；在根空间（路径为空）时为空。
pub fn names(snap: &Snapshot, path: &[Id]) -> Vec<String> {
    let Some(first) = path.first() else { return Vec::new() };
    let inst = |id: &Id| snap.instances.binary_search_by_key(id, |i| i.id).ok().map(|k| &snap.instances[k]);
    let root = inst(first).and_then(|i| snap.regions.get(&i.region)).map(|r| r.name.clone()).unwrap_or_default();
    let titles = path.iter().map(|id| inst(id).and_then(|i| snap.nodes.get(&i.node)).map(|n| n.title.clone()).unwrap_or_default());
    std::iter::once(root).chain(titles).collect()
}
