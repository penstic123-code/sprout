//! 位置栏（kb-ui 画，白板露出来那块的左上角：导航条下面、聊天面板右边）：从"首页"起，眼前在哪几层区域里，一行小字，层级之间一枚 › 箭头。
//! 在哪里每帧从画出来的东西算（`located`，只读这一帧摊开的区域，不另查）；这里只摆控件、把点了哪一格变成意图，飞过去在 nav.rs `crumb_go`。
//! 纯文字，没有框、没有底：外面几格是 `[ui.crumb]`（淡），最里面一格是 `[ui.crumb_current]`（大一档、墨色），每一格都能点；
//! 箭头是 `[ui.crumb_arrow]`；离窗口边、行高跟 `[ui.board_bar]`。

use kb_domain::{Id, Snapshot};
use kb_layout::space::ancestors;
use kb_scene::{draw::Rect, hit::Index};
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

/// 眼前在哪几层框里（从外往里的实例 id）：从里往外找第一块"包含 area 中心、而且屏上短边不小于 area 短边 share 倍、或只当背景（walk.rs，名字不在地图上）"的区域，连它外面各层。
/// 一块都够不上就是开着的单独的板 `here`（主地图上是空）。
pub fn located(index: &Index, snap: &Snapshot, area: Rect, here: Option<Id>, share: f32) -> Vec<Id> {
    let short = |r: Rect| (r[2] - r[0]).min(r[3] - r[1]);
    let least = short(area) * share;
    let deepest = index.region_at([(area[0] + area[2]) / 2.0, (area[1] + area[3]) / 2.0]);
    let big = deepest.and_then(|hit| ancestors(snap, hit).find(|i| index.rect(i.id).is_some_and(|r| short(r) >= least)));
    match big {
        Some(inner) => {
            let mut path: Vec<Id> = ancestors(snap, inner.id).map(|i| i.id).collect();
            path.reverse();
            path
        }
        None => here.into_iter().collect(),
    }
}

/// 第一格的字：根空间之上的"首页"。
const HOME: &str = "首页";
/// 返回栈非空时位置栏最右端的轻量返回钮（复用 `[ui.crumb]`）。
const BACK: &str = "← 返回";

/// 位置栏点击意图。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Action {
    /// 点了第 k 格：0 = "首页"，1 = 区域名，k + 2 = path[k]。
    Level(usize),
    /// 点了最右端的「← 返回」。
    Back,
}

fn id(level: usize) -> UiId {
    UiId::new("crumbs").child(level)
}

fn back_id() -> UiId {
    UiId::new("crumbs").part("back")
}

impl Crumbs {
    /// path：眼前在哪几层框里（名字按 `names` 取，换了快照或路径才重取）；has_back：返回栈非空时在最右端画「← 返回」；
    /// area：白板露出来的那块（layers.rs `board_area`，物理像素），贴它的左上角。每格登记进命中表。
    #[allow(clippy::too_many_arguments)]
    pub fn frame(&mut self, ui: &mut Ui, theme: &Theme, snap: &Snapshot, path: &[Id], has_back: bool, area: kb_scene::draw::Rect, d: f32) {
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
            let cid = id(k);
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
            ui.button_faded(cid, cell, None, name, part, Flags::default(), fade);
            ui.claim(cell);
            x = cell[2];
        }
        if has_back {
            let s = theme.ui_style("crumb", &[]);
            let h = s.size[1] * d;
            let top = area[1] + bar.padding * d + (bar.size[1] * d - h) / 2.0;
            let gap = s.padding * d;
            x += gap;
            let w = (measure.width(BACK, font_of(&s.title, &theme.global.font), s.title.size, s.title.weight, s.title.tracking) * d).ceil() + s.padding * d * 2.0;
            let cell = [x, top, x + w, top + h];
            ui.button_faded(back_id(), cell, None, BACK, "crumb", Flags::default(), 1.0);
            ui.claim(cell);
        }
    }

    /// 点了哪一格或「← 返回」；depth：path 有几层。
    pub fn handle(&self, events: &[Event], depth: usize) -> Option<Action> {
        events.iter().find_map(|e| match *e {
            Event::Clicked(i) if i == back_id() => Some(Action::Back),
            Event::Clicked(i) => (0..depth + 2).find(|&level| i == id(level)).map(Action::Level),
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
